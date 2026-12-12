use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuBuilder, MenuItem, PredefinedMenuItem, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::core::check_tun_privilege;
use crate::settings::{load_settings, save_settings, WispSettings};
use crate::sysproxy::{apply_system_proxy, apply_tun_dns};
use crate::{enter_lightweight_mode, open_main_window, AppState};

const TRAY_ID: &str = "wisp-tray";
const MAX_TRAY_GROUPS: usize = 12;
const MAX_TRAY_NODES_PER_GROUP: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayProxyNode {
    pub name: String,
    pub delay_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayProxyGroup {
    pub name: String,
    pub now: Option<String>,
    pub nodes: Vec<TrayProxyNode>,
    pub total_nodes: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrayProxySnapshot {
    pub core_running: bool,
    pub active_leaf: Option<String>,
    pub groups: Vec<TrayProxyGroup>,
}

type ProxyMenuMap = HashMap<String, (String, String)>;

pub struct TrayState {
    refresh_gen: AtomicU64,
    cached_proxies: Mutex<TrayProxySnapshot>,
    proxy_menu_map: Mutex<ProxyMenuMap>,
}

impl TrayState {
    pub fn new() -> Self {
        Self {
            refresh_gen: AtomicU64::new(0),
            cached_proxies: Mutex::new(TrayProxySnapshot::default()),
            proxy_menu_map: Mutex::new(HashMap::new()),
        }
    }

    pub fn cached_snapshot(&self) -> TrayProxySnapshot {
        self.cached_proxies
            .lock()
            .expect("tray proxy cache poisoned")
            .clone()
    }

    pub fn set_cached_snapshot(&self, snapshot: TrayProxySnapshot) {
        let mut guard = self
            .cached_proxies
            .lock()
            .expect("tray proxy cache poisoned");
        *guard = snapshot;
    }

    pub fn set_proxy_menu_map(&self, map: ProxyMenuMap) {
        let mut guard = self
            .proxy_menu_map
            .lock()
            .expect("tray proxy menu map poisoned");
        *guard = map;
    }

    pub fn lookup_proxy_selection(&self, id: &str) -> Option<(String, String)> {
        self.proxy_menu_map
            .lock()
            .expect("tray proxy menu map poisoned")
            .get(id)
            .cloned()
    }

    pub fn next_refresh_gen(&self) -> u64 {
        self.refresh_gen.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn current_refresh_gen(&self) -> u64 {
        self.refresh_gen.load(Ordering::SeqCst)
    }
}

pub fn truncate_label(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let prefix: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{prefix}…")
}

pub fn format_node_menu_label(node: &TrayProxyNode) -> String {
    match node.delay_ms {
        Some(ms) => format!("{} ({} ms)", truncate_label(&node.name, 42), ms),
        None => truncate_label(&node.name, 48),
    }
}

pub fn format_tray_tooltip(
    settings: &WispSettings,
    is_lightweight: bool,
    active_leaf: Option<&str>,
) -> String {
    let brand = if is_lightweight {
        "Wisp（轻量）".to_string()
    } else {
        "Wisp".to_string()
    };
    let mode_label = match settings.mode.as_str() {
        "global" => "全局模式",
        "direct" => "直连模式",
        _ => "规则模式",
    };
    let mut parts = vec![brand, mode_label.to_string()];
    if let Some(leaf) = active_leaf.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(truncate_label(leaf, 28));
    }
    if settings.system_proxy {
        parts.push("系统代理".to_string());
    }
    if settings.tun_enabled {
        parts.push("TUN".to_string());
    }
    parts.join(" · ")
}

fn is_selectable_group_type(kind: &str) -> bool {
    matches!(kind, "Selector" | "URLTest" | "Fallback" | "LoadBalance")
}

fn extract_node_delay(
    proxies_map: &serde_json::Map<String, Value>,
    node_name: &str,
) -> Option<u64> {
    let history = proxies_map.get(node_name)?.get("history")?.as_array()?;
    let last_delay = history.last()?.get("delay")?.as_u64()?;
    if last_delay > 0 {
        Some(last_delay)
    } else {
        None
    }
}

#[derive(Clone)]
struct ParsedGroup<'a> {
    name: &'a str,
    kind: &'a str,
    now: Option<String>,
    all: Vec<String>,
}

fn resolve_proxy_chain(
    proxies_map: &serde_json::Map<String, Value>,
    start_group: &str,
    max_depth: usize,
) -> Vec<String> {
    let mut chain = Vec::new();
    let mut visited = HashSet::new();
    visited.insert(start_group.to_string());

    let mut current = proxies_map
        .get(start_group)
        .and_then(|v| v.get("now"))
        .and_then(|v| v.as_str())
        .map(str::to_string);

    while let Some(name) = current {
        if chain.len() >= max_depth || visited.contains(&name) {
            break;
        }
        visited.insert(name.clone());
        chain.push(name.clone());
        current = proxies_map
            .get(&name)
            .and_then(|v| v.get("now"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
    }

    chain
}

pub fn parse_tray_proxy_snapshot(
    proxies_json: &Value,
    rules_json: Option<&Value>,
    mode: &str,
) -> TrayProxySnapshot {
    let Some(proxies_map) = proxies_json.get("proxies").and_then(|v| v.as_object()) else {
        return TrayProxySnapshot {
            core_running: true,
            active_leaf: if mode == "direct" {
                Some("直连".to_string())
            } else {
                None
            },
            groups: Vec::new(),
        };
    };

    let mut selectable: HashMap<&str, ParsedGroup<'_>> = HashMap::new();
    for (key, val) in proxies_map {
        let name = val
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(key.as_str());
        let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if !is_selectable_group_type(kind) {
            continue;
        }
        let all: Vec<String> = val
            .get("all")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if all.is_empty() {
            continue;
        }
        let now = val.get("now").and_then(|v| v.as_str()).map(str::to_string);
        selectable.insert(
            name,
            ParsedGroup {
                name,
                kind,
                now,
                all,
            },
        );
    }

    let mut referenced_by_non_global: HashSet<&str> = HashSet::new();
    for group in selectable.values() {
        if group.name == "GLOBAL" {
            continue;
        }
        for member in &group.all {
            if member != group.name {
                if let Some(target) = selectable.get(member.as_str()) {
                    referenced_by_non_global.insert(target.name);
                }
            }
        }
    }

    let match_target_name = rules_json
        .and_then(|r| r.get("rules"))
        .and_then(|v| v.as_array())
        .and_then(|rules| {
            rules.iter().find(|rule| {
                rule.get("type")
                    .and_then(|v| v.as_str())
                    .map(|t| t.trim().eq_ignore_ascii_case("MATCH"))
                    .unwrap_or(false)
            })
        })
        .and_then(|rule| rule.get("proxy"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|name| !name.is_empty() && *name != "GLOBAL");

    let global_order: Vec<&str> = selectable
        .get("GLOBAL")
        .map(|g| g.all.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let global_order_set: HashSet<&str> = global_order.iter().copied().collect();

    let mut root_parents: Vec<&ParsedGroup<'_>> = selectable
        .values()
        .filter(|g| {
            g.name != "GLOBAL"
                && !global_order_set.contains(g.name)
                && !referenced_by_non_global.contains(g.name)
                && g.all
                    .iter()
                    .any(|m| m != g.name && selectable.contains_key(m.as_str()))
        })
        .collect();
    root_parents.sort_by(|a, b| {
        let a_manual = u8::from(a.kind != "Selector");
        let b_manual = u8::from(b.kind != "Selector");
        a_manual.cmp(&b_manual).then_with(|| a.name.cmp(b.name))
    });

    let mut ordered_all: Vec<&ParsedGroup<'_>> = Vec::with_capacity(selectable.len());
    let mut seen: HashSet<&str> = HashSet::new();

    if let Some(target_name) = match_target_name {
        if let Some(target_group) = selectable.get(target_name) {
            ordered_all.push(target_group);
            seen.insert(target_group.name);
        }
    }

    for root in root_parents {
        if seen.insert(root.name) {
            ordered_all.push(root);
        }
    }

    for name in &global_order {
        if *name == "GLOBAL" || seen.contains(*name) {
            continue;
        }
        if let Some(group) = selectable.get(*name) {
            ordered_all.push(group);
            seen.insert(group.name);
        }
    }

    let mut remaining: Vec<&ParsedGroup<'_>> = selectable
        .values()
        .filter(|g| g.name != "GLOBAL" && !seen.contains(g.name))
        .collect();
    remaining.sort_by(|a, b| {
        let a_manual = u8::from(a.kind != "Selector");
        let b_manual = u8::from(b.kind != "Selector");
        a_manual.cmp(&b_manual).then_with(|| a.name.cmp(b.name))
    });
    for group in remaining {
        seen.insert(group.name);
        ordered_all.push(group);
    }

    if let Some(global_group) = selectable.get("GLOBAL") {
        ordered_all.push(global_group);
    }

    let active_leaf = if mode == "direct" {
        Some("直连".to_string())
    } else {
        let primary_group = if mode == "global" {
            ordered_all
                .iter()
                .copied()
                .find(|g| g.name == "GLOBAL")
                .or_else(|| ordered_all.first().copied())
        } else {
            match_target_name
                .and_then(|name| ordered_all.iter().copied().find(|g| g.name == name))
                .or_else(|| {
                    ordered_all.iter().copied().find(|g| {
                        g.name != "GLOBAL"
                            && !referenced_by_non_global.contains(g.name)
                            && g.all
                                .iter()
                                .any(|m| m != g.name && selectable.contains_key(m.as_str()))
                    })
                })
                .or_else(|| ordered_all.iter().copied().find(|g| g.name != "GLOBAL"))
                .or_else(|| ordered_all.first().copied())
        };

        primary_group.and_then(|entry| {
            let chain = resolve_proxy_chain(proxies_map, entry.name, 6);
            chain.last().cloned().or_else(|| entry.now.clone())
        })
    };

    let mut selector_groups: Vec<&ParsedGroup<'_>> = ordered_all
        .into_iter()
        .filter(|g| g.kind == "Selector")
        .collect();

    if mode == "global" {
        if let Some(pos) = selector_groups.iter().position(|g| g.name == "GLOBAL") {
            let global = selector_groups.remove(pos);
            selector_groups.insert(0, global);
        }
    }

    selector_groups.truncate(MAX_TRAY_GROUPS);

    let groups = selector_groups
        .into_iter()
        .map(|g| {
            let total_nodes = g.all.len();
            let chosen_names: Vec<String> = if total_nodes <= MAX_TRAY_NODES_PER_GROUP {
                g.all.clone()
            } else {
                let mut slice: Vec<String> = g
                    .all
                    .iter()
                    .take(MAX_TRAY_NODES_PER_GROUP - 1)
                    .cloned()
                    .collect();
                let active_in_prefix = g
                    .now
                    .as_deref()
                    .map(|now_name| slice.iter().any(|item| item == now_name))
                    .unwrap_or(true);
                if !active_in_prefix {
                    if let Some(now_name) = g.now.as_deref() {
                        if g.all.iter().any(|item| item == now_name) {
                            slice.push(now_name.to_string());
                        } else if let Some(next_item) = g.all.get(MAX_TRAY_NODES_PER_GROUP - 1) {
                            slice.push(next_item.clone());
                        }
                    }
                } else if let Some(next_item) = g.all.get(MAX_TRAY_NODES_PER_GROUP - 1) {
                    slice.push(next_item.clone());
                }
                slice
            };

            let nodes = chosen_names
                .into_iter()
                .map(|node_name| TrayProxyNode {
                    delay_ms: extract_node_delay(proxies_map, &node_name),
                    name: node_name,
                })
                .collect();

            TrayProxyGroup {
                name: g.name.to_string(),
                now: g.now.clone(),
                nodes,
                total_nodes,
            }
        })
        .collect();

    TrayProxySnapshot {
        core_running: true,
        active_leaf,
        groups,
    }
}

fn build_tray_menu(
    app: &AppHandle,
    settings: &WispSettings,
    is_lightweight: bool,
    snapshot: &TrayProxySnapshot,
) -> tauri::Result<(Menu<tauri::Wry>, ProxyMenuMap)> {
    let mut proxy_menu_map = HashMap::new();

    let open_label = if is_lightweight {
        "打开主界面"
    } else {
        "显示主界面"
    };
    let open_item = MenuItem::with_id(app, "open", open_label, true, None::<&str>)?;
    let lightweight_item = CheckMenuItem::with_id(
        app,
        "lightweight",
        "轻量模式",
        true,
        is_lightweight,
        None::<&str>,
    )?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sysproxy_item = CheckMenuItem::with_id(
        app,
        "sysproxy",
        "系统代理",
        true,
        settings.system_proxy,
        None::<&str>,
    )?;
    let tun_item = CheckMenuItem::with_id(
        app,
        "tun",
        "TUN 虚拟网卡",
        true,
        settings.tun_enabled,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let mode_rule = CheckMenuItem::with_id(
        app,
        "mode_rule",
        "规则模式",
        true,
        settings.mode == "rule",
        None::<&str>,
    )?;
    let mode_global = CheckMenuItem::with_id(
        app,
        "mode_global",
        "全局模式",
        true,
        settings.mode == "global",
        None::<&str>,
    )?;
    let mode_direct = CheckMenuItem::with_id(
        app,
        "mode_direct",
        "直连模式",
        true,
        settings.mode == "direct",
        None::<&str>,
    )?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    let mut builder = MenuBuilder::new(app)
        .item(&open_item)
        .item(&lightweight_item)
        .item(&sep1)
        .item(&sysproxy_item)
        .item(&tun_item)
        .item(&sep2)
        .item(&mode_rule)
        .item(&mode_global)
        .item(&mode_direct)
        .item(&sep3);

    if !snapshot.core_running {
        let unavailable = MenuItem::with_id(
            app,
            "proxies_unavailable",
            "代理节点（内核未运行）",
            false,
            None::<&str>,
        )?;
        builder = builder.item(&unavailable);
    } else if snapshot.groups.is_empty() {
        let refresh_item =
            MenuItem::with_id(app, "refresh_proxies", "刷新节点列表", true, None::<&str>)?;
        let empty_submenu = SubmenuBuilder::new(app, "代理节点（暂无策略组）")
            .item(&refresh_item)
            .build()?;
        builder = builder.item(&empty_submenu);
    } else {
        let root_title = match snapshot
            .active_leaf
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(leaf) => format!("代理节点 · {}", truncate_label(leaf, 24)),
            None => "代理节点".to_string(),
        };
        let mut root_submenu = SubmenuBuilder::new(app, root_title);
        let mut counter = 0usize;

        for (group_idx, group) in snapshot.groups.iter().enumerate() {
            let group_title = match group
                .now
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(now_name) => format!(
                    "{} · {}",
                    truncate_label(&group.name, 22),
                    truncate_label(now_name, 24)
                ),
                None => truncate_label(&group.name, 36),
            };
            let mut group_submenu = SubmenuBuilder::new(app, group_title);

            for node in &group.nodes {
                let item_id = format!("proxy_sel_{counter}");
                counter += 1;
                let checked = group.now.as_deref() == Some(node.name.as_str());
                let label = format_node_menu_label(node);
                let node_item =
                    CheckMenuItem::with_id(app, &item_id, label, true, checked, None::<&str>)?;
                proxy_menu_map.insert(item_id, (group.name.clone(), node.name.clone()));
                group_submenu = group_submenu.item(&node_item);
            }

            if group.total_nodes > group.nodes.len() {
                let hint_id = format!("proxy_more_{group_idx}");
                let hint_label = format!(
                    "仅显示前 {} / {} 个节点，更多请打开主界面",
                    group.nodes.len(),
                    group.total_nodes
                );
                let hint_item = MenuItem::with_id(app, hint_id, hint_label, false, None::<&str>)?;
                group_submenu = group_submenu.separator().item(&hint_item);
            }

            let built_group = group_submenu.build()?;
            root_submenu = root_submenu.item(&built_group);
        }

        let refresh_item =
            MenuItem::with_id(app, "refresh_proxies", "刷新节点列表", true, None::<&str>)?;
        let built_root = root_submenu.separator().item(&refresh_item).build()?;
        builder = builder.item(&built_root);
    }

    let sep4 = PredefinedMenuItem::separator(app)?;
    let reload_item = MenuItem::with_id(app, "reload", "重载配置", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 Wisp", true, None::<&str>)?;

    let menu = builder
        .item(&sep4)
        .item(&reload_item)
        .item(&quit_item)
        .build()?;

    Ok((menu, proxy_menu_map))
}

pub fn sync_tray_interaction_mode(app: &AppHandle, is_lightweight: bool) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_show_menu_on_left_click(is_lightweight);
    }
}

pub fn apply_tray_menu_cached(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let state = app.state::<AppState>();
        let settings = load_settings(&state.app_data_dir);
        let is_lightweight = state.is_lightweight_mode();
        let snapshot = state.tray.cached_snapshot();

        if let Ok((menu, menu_map)) = build_tray_menu(app, &settings, is_lightweight, &snapshot) {
            state.tray.set_proxy_menu_map(menu_map);
            let _ = tray.set_menu(Some(menu));
        }
        let _ = tray.set_tooltip(Some(format_tray_tooltip(
            &settings,
            is_lightweight,
            snapshot.active_leaf.as_deref(),
        )));
        let _ = tray.set_show_menu_on_left_click(is_lightweight);
    }
}

pub async fn refresh_tray_now(app: &AppHandle) {
    let state = app.state::<AppState>();
    let gen = state.tray.next_refresh_gen();
    let settings = load_settings(&state.app_data_dir);

    if !state.core.get_status().running {
        state.tray.set_cached_snapshot(TrayProxySnapshot::default());
        apply_tray_menu_cached(app);
        return;
    }

    let (proxies_res, rules_res) = tokio::join!(
        tokio::time::timeout(
            Duration::from_secs(3),
            state.core.api_request("GET", "/proxies", None)
        ),
        tokio::time::timeout(
            Duration::from_secs(3),
            state.core.api_request("GET", "/rules", None)
        ),
    );

    if state.tray.current_refresh_gen() != gen {
        return;
    }

    if let Ok(Ok(proxies_json)) = proxies_res {
        let rules_json = rules_res.ok().and_then(|res| res.ok());
        let snapshot =
            parse_tray_proxy_snapshot(&proxies_json, rules_json.as_ref(), &settings.mode);
        state.tray.set_cached_snapshot(snapshot);
    } else {
        let mut prev = state.tray.cached_snapshot();
        prev.core_running = state.core.get_status().running;
        if !prev.core_running {
            prev = TrayProxySnapshot::default();
        }
        state.tray.set_cached_snapshot(prev);
    }

    apply_tray_menu_cached(app);
}

pub fn refresh_tray(app: &AppHandle) {
    apply_tray_menu_cached(app);
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        refresh_tray_now(&handle).await;
    });
}

pub fn setup_tray(app: &AppHandle, initial_lightweight: bool) -> tauri::Result<()> {
    let state = app.state::<AppState>();
    let settings = load_settings(&state.app_data_dir);
    let snapshot = state.tray.cached_snapshot();
    let (menu, menu_map) = build_tray_menu(app, &settings, initial_lightweight, &snapshot)?;
    state.tray.set_proxy_menu_map(menu_map);
    let tooltip = format_tray_tooltip(
        &settings,
        initial_lightweight,
        snapshot.active_leaf.as_deref(),
    );
    let icon = Image::from_bytes(include_bytes!("../icons/tray-icon.png"))?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(&tooltip)
        .menu(&menu)
        .show_menu_on_left_click(initial_lightweight)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app_handle = tray.app_handle();
                let state = app_handle.state::<AppState>();
                if !state.is_lightweight_mode() && app_handle.get_webview_window("main").is_some() {
                    open_main_window(app_handle);
                }
            }
        })
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => open_main_window(app),
            "lightweight" => {
                if app.state::<AppState>().is_lightweight_mode() {
                    open_main_window(app);
                } else {
                    enter_lightweight_mode(app, false);
                }
            }
            "refresh_proxies" => refresh_tray(app),
            id if id.starts_with("proxy_sel_") => {
                let selection = app.state::<AppState>().tray.lookup_proxy_selection(id);
                if let Some((group, node)) = selection {
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let state = handle.state::<AppState>();
                        if state.core.select_proxy(&group, &node).await.is_ok() {
                            refresh_tray_now(&handle).await;
                            let _ = handle.emit("wisp://state-changed", ());
                        } else {
                            refresh_tray_now(&handle).await;
                        }
                    });
                }
            }
            "sysproxy" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let mut settings = load_settings(&state.app_data_dir);
                    let next = !settings.system_proxy;
                    if apply_system_proxy(next, settings.mixed_port).is_ok() {
                        settings.system_proxy = next;
                        let _ = save_settings(&state.app_data_dir, &settings);
                        apply_tray_menu_cached(&handle);
                        let _ = handle.emit("wisp://state-changed", ());
                    }
                });
            }
            "tun" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let mut settings = load_settings(&state.app_data_dir);
                    let next = !settings.tun_enabled;
                    if next {
                        let priv_status =
                            check_tun_privilege(settings.core_path.as_deref(), &state.app_data_dir);
                        if !priv_status.authorized {
                            open_main_window(&handle);
                            return;
                        }
                    }
                    settings.tun_enabled = next;
                    let _ = save_settings(&state.app_data_dir, &settings);
                    if state.core.get_status().running {
                        let patch = if next {
                            serde_json::json!({
                                "tun": {
                                    "enable": true,
                                    "stack": settings.tun_stack,
                                    "auto-route": settings.tun_auto_route,
                                    "auto-detect-interface": settings.tun_auto_detect_interface,
                                    "strict-route": settings.tun_strict_route,
                                    "endpoint-independent-nat": true,
                                    "mtu": settings.tun_mtu,
                                    "dns-hijack": ["any:53", "tcp://any:53"]
                                }
                            })
                        } else {
                            serde_json::json!({ "tun": { "enable": false } })
                        };
                        if state.core.patch_configs(patch).await.is_err() {
                            let _ = state
                                .core
                                .restart(
                                    &state.app_data_dir,
                                    &settings,
                                    state.resource_dir.as_deref(),
                                )
                                .await;
                        }
                        if next {
                            tokio::time::sleep(Duration::from_millis(250)).await;
                            if state.core.is_tun_active().await {
                                let _ = apply_tun_dns(&state.app_data_dir, true);
                            } else {
                                settings.tun_enabled = false;
                                let _ = save_settings(&state.app_data_dir, &settings);
                                let _ = apply_tun_dns(&state.app_data_dir, false);
                            }
                        } else {
                            let _ = apply_tun_dns(&state.app_data_dir, false);
                        }
                        state
                            .core
                            .refresh_runtime_conflicts(&state.app_data_dir, &settings)
                            .await;
                    } else {
                        let _ = apply_tun_dns(&state.app_data_dir, false);
                    }
                    refresh_tray_now(&handle).await;
                    let _ = handle.emit("wisp://state-changed", ());
                });
            }
            "mode_rule" | "mode_global" | "mode_direct" => {
                let mode = event.id.as_ref().trim_start_matches("mode_").to_string();
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let _ = state.core.patch_mode(&mode).await;
                    let mut settings = load_settings(&state.app_data_dir);
                    settings.mode = mode;
                    let _ = save_settings(&state.app_data_dir, &settings);
                    refresh_tray_now(&handle).await;
                    let _ = handle.emit("wisp://state-changed", ());
                });
            }
            "reload" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let _ = state
                        .core
                        .reload_config(&state.app_data_dir, state.resource_dir.as_deref())
                        .await;
                    refresh_tray_now(&handle).await;
                    let _ = handle.emit("wisp://state-changed", ());
                });
            }
            "quit" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    let settings = load_settings(&state.app_data_dir);
                    if settings.system_proxy {
                        let _ = apply_system_proxy(false, 0);
                    }
                    let _ = apply_tun_dns(&state.app_data_dir, false);
                    state.core.shutdown_cleanly(settings.tun_enabled).await;
                    handle.exit(0);
                });
            }
            _ => {}
        });

    #[cfg(target_os = "macos")]
    {
        builder = builder.icon_templated(icon);
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_cjk_and_emoji_labels_on_char_boundaries() {
        assert_eq!(truncate_label("香港-01🇭🇰", 10), "香港-01🇭🇰");
        assert_eq!(truncate_label("日本高速节点🇺🇸-01", 6), "日本高速节…");
        assert_eq!(truncate_label("abc", 0), "");
    }

    #[test]
    fn formats_tray_tooltip_for_normal_and_lightweight_modes() {
        let settings = WispSettings {
            mode: "rule".to_string(),
            system_proxy: true,
            tun_enabled: true,
            ..Default::default()
        };

        assert_eq!(
            format_tray_tooltip(&settings, false, Some("香港-01")),
            "Wisp · 规则模式 · 香港-01 · 系统代理 · TUN"
        );
        assert_eq!(
            format_tray_tooltip(&settings, true, Some("香港-01")),
            "Wisp（轻量） · 规则模式 · 香港-01 · 系统代理 · TUN"
        );
    }

    #[test]
    fn parses_proxy_snapshot_with_match_rule_nested_chain_and_latency() {
        let proxies = serde_json::json!({
            "proxies": {
                "GLOBAL": {
                    "name": "GLOBAL",
                    "type": "Selector",
                    "all": ["Proxy", "Auto"],
                    "now": "Proxy"
                },
                "Proxy": {
                    "name": "Proxy",
                    "type": "Selector",
                    "all": ["Auto", "HK-01", "US-01"],
                    "now": "Auto"
                },
                "Auto": {
                    "name": "Auto",
                    "type": "URLTest",
                    "all": ["HK-01", "US-01"],
                    "now": "HK-01"
                },
                "HK-01": {
                    "name": "HK-01",
                    "type": "Shadowsocks",
                    "history": [{ "delay": 120 }, { "delay": 42 }]
                },
                "US-01": {
                    "name": "US-01",
                    "type": "Shadowsocks",
                    "history": [{ "delay": 0 }]
                }
            }
        });
        let rules = serde_json::json!({
            "rules": [
                { "type": "Domain", "payload": "example.com", "proxy": "DIRECT" },
                { "type": "MATCH", "payload": "", "proxy": "Proxy" }
            ]
        });

        let rule_snap = parse_tray_proxy_snapshot(&proxies, Some(&rules), "rule");
        assert!(rule_snap.core_running);
        assert_eq!(rule_snap.active_leaf.as_deref(), Some("HK-01"));
        // Auto is URLTest, so only Selector groups (Proxy, GLOBAL) appear in submenu
        assert_eq!(rule_snap.groups.len(), 2);
        assert_eq!(rule_snap.groups[0].name, "Proxy");
        assert_eq!(rule_snap.groups[1].name, "GLOBAL");
        assert_eq!(rule_snap.groups[0].nodes[1].delay_ms, Some(42));
        assert_eq!(rule_snap.groups[0].nodes[2].delay_ms, None);

        let global_snap = parse_tray_proxy_snapshot(&proxies, Some(&rules), "global");
        assert_eq!(global_snap.groups[0].name, "GLOBAL");
        assert_eq!(global_snap.active_leaf.as_deref(), Some("HK-01"));

        let direct_snap = parse_tray_proxy_snapshot(&proxies, Some(&rules), "direct");
        assert_eq!(direct_snap.active_leaf.as_deref(), Some("直连"));
    }

    #[test]
    fn preserves_active_node_when_group_exceeds_sixty_nodes() {
        let mut all_nodes = Vec::new();
        let mut proxies_obj = serde_json::Map::new();
        for i in 0..80 {
            let name = format!("Node-{i:02}");
            all_nodes.push(Value::String(name.clone()));
            proxies_obj.insert(
                name.clone(),
                serde_json::json!({ "name": name, "type": "Shadowsocks" }),
            );
        }
        proxies_obj.insert(
            "BigGroup".to_string(),
            serde_json::json!({
                "name": "BigGroup",
                "type": "Selector",
                "all": all_nodes,
                "now": "Node-75"
            }),
        );

        let snap =
            parse_tray_proxy_snapshot(&serde_json::json!({ "proxies": proxies_obj }), None, "rule");
        assert_eq!(snap.groups.len(), 1);
        assert_eq!(snap.groups[0].total_nodes, 80);
        assert_eq!(snap.groups[0].nodes.len(), MAX_TRAY_NODES_PER_GROUP);
        assert!(snap.groups[0].nodes.iter().any(|n| n.name == "Node-75"));
    }
}
