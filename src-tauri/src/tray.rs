use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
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
    pub active_leaf_group: Option<String>,
    pub active_leaf: Option<String>,
    pub groups: Vec<TrayProxyGroup>,
}

type ProxyMenuMap = HashMap<String, (String, String)>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct TrayMenuKey {
    mode: String,
    system_proxy: bool,
    tun_enabled: bool,
    is_lightweight: bool,
    snapshot: TrayProxySnapshot,
}

impl TrayMenuKey {
    fn from_state(
        settings: &WispSettings,
        is_lightweight: bool,
        snapshot: &TrayProxySnapshot,
    ) -> Self {
        Self {
            mode: settings.mode.clone(),
            system_proxy: settings.system_proxy,
            tun_enabled: settings.tun_enabled,
            is_lightweight,
            snapshot: snapshot.clone(),
        }
    }
}

pub struct TrayState {
    refresh_gen: AtomicU64,
    cached_proxies: Mutex<TrayProxySnapshot>,
    proxy_menu_map: Mutex<ProxyMenuMap>,
    last_menu_key: Mutex<Option<TrayMenuKey>>,
    last_left_click_menu: Mutex<Option<bool>>,
    #[cfg(not(target_os = "macos"))]
    last_tooltip: Mutex<Option<String>>,
}

impl TrayState {
    pub fn new() -> Self {
        Self {
            refresh_gen: AtomicU64::new(0),
            cached_proxies: Mutex::new(TrayProxySnapshot::default()),
            proxy_menu_map: Mutex::new(HashMap::new()),
            last_menu_key: Mutex::new(None),
            last_left_click_menu: Mutex::new(None),
            #[cfg(not(target_os = "macos"))]
            last_tooltip: Mutex::new(None),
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

#[cfg(any(test, not(target_os = "macos")))]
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

struct OrderedProxyTopology<'a> {
    selectable: HashMap<&'a str, ParsedGroup<'a>>,
    ordered_names: Vec<&'a str>,
    primary_group_name: Option<&'a str>,
}

fn analyze_proxy_topology<'a>(
    proxies_map: &'a serde_json::Map<String, Value>,
    rules_json: Option<&'a Value>,
    mode: &str,
) -> OrderedProxyTopology<'a> {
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

    let mut ordered_names: Vec<&str> = Vec::with_capacity(selectable.len());
    let mut seen: HashSet<&str> = HashSet::new();

    if let Some(target_name) = match_target_name {
        if let Some(target_group) = selectable.get(target_name) {
            ordered_names.push(target_group.name);
            seen.insert(target_group.name);
        }
    }

    for root in root_parents {
        if seen.insert(root.name) {
            ordered_names.push(root.name);
        }
    }

    for name in &global_order {
        if *name == "GLOBAL" || seen.contains(*name) {
            continue;
        }
        if let Some(group) = selectable.get(*name) {
            ordered_names.push(group.name);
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
        ordered_names.push(group.name);
    }

    if let Some(global_group) = selectable.get("GLOBAL") {
        ordered_names.push(global_group.name);
    }

    let primary_group_name = if mode == "direct" {
        None
    } else if mode == "global" {
        ordered_names
            .iter()
            .copied()
            .find(|&n| n == "GLOBAL")
            .or_else(|| ordered_names.first().copied())
    } else {
        match_target_name
            .and_then(|target| ordered_names.iter().copied().find(|&n| n == target))
            .or_else(|| {
                ordered_names.iter().copied().find(|&n| {
                    n != "GLOBAL"
                        && !referenced_by_non_global.contains(n)
                        && selectable
                            .get(n)
                            .map(|g| {
                                g.all
                                    .iter()
                                    .any(|m| m != g.name && selectable.contains_key(m.as_str()))
                            })
                            .unwrap_or(false)
                })
            })
            .or_else(|| ordered_names.iter().copied().find(|&n| n != "GLOBAL"))
            .or_else(|| ordered_names.first().copied())
    };

    OrderedProxyTopology {
        selectable,
        ordered_names,
        primary_group_name,
    }
}

pub fn resolve_selection_cascade(
    proxies_json: &Value,
    rules_json: Option<&Value>,
    mode: &str,
    target_group: &str,
    target_node: &str,
) -> Vec<(String, String)> {
    let mut steps = vec![(target_group.to_string(), target_node.to_string())];
    if mode == "direct" {
        return steps;
    }

    let Some(proxies_map) = proxies_json.get("proxies").and_then(|v| v.as_object()) else {
        return steps;
    };

    let topology = analyze_proxy_topology(proxies_map, rules_json, mode);
    let Some(entry_name) = topology.primary_group_name else {
        return steps;
    };
    let Some(entry_group) = topology.selectable.get(entry_name) else {
        return steps;
    };

    if entry_name == target_group || entry_group.kind != "Selector" {
        return steps;
    }

    let mut queue: VecDeque<Vec<&str>> = VecDeque::new();
    queue.push_back(vec![entry_name]);
    let mut visited: HashSet<&str> = HashSet::new();
    visited.insert(entry_name);
    let mut found_path: Option<Vec<&str>> = None;

    while let Some(path) = queue.pop_front() {
        let tail = *path.last().expect("non-empty BFS path");
        if tail == target_group {
            found_path = Some(path);
            break;
        }
        let Some(tail_group) = topology.selectable.get(tail) else {
            continue;
        };
        if tail_group.kind != "Selector" {
            continue;
        }
        for member in &tail_group.all {
            let member_str = member.as_str();
            if visited.contains(member_str) {
                continue;
            }
            let is_target_or_selector = member_str == target_group
                || topology
                    .selectable
                    .get(member_str)
                    .map(|g| g.kind == "Selector")
                    .unwrap_or(false);
            if is_target_or_selector {
                visited.insert(member_str);
                let mut next_path = path.clone();
                next_path.push(member_str);
                queue.push_back(next_path);
            }
        }
    }

    if let Some(path) = found_path {
        for i in (0..path.len() - 1).rev() {
            let parent_group = path[i];
            let child_target = path[i + 1];
            let current_now = topology
                .selectable
                .get(parent_group)
                .and_then(|g| g.now.as_deref());
            if current_now != Some(child_target) {
                steps.push((parent_group.to_string(), child_target.to_string()));
            }
        }
        return steps;
    }

    if entry_group.all.iter().any(|m| m == target_node)
        && entry_group.now.as_deref() != Some(target_node)
    {
        steps.push((entry_name.to_string(), target_node.to_string()));
    }

    steps
}

pub fn parse_tray_proxy_snapshot(
    proxies_json: &Value,
    rules_json: Option<&Value>,
    mode: &str,
) -> TrayProxySnapshot {
    let Some(proxies_map) = proxies_json.get("proxies").and_then(|v| v.as_object()) else {
        return TrayProxySnapshot {
            core_running: true,
            active_leaf_group: None,
            active_leaf: if mode == "direct" {
                Some("直连".to_string())
            } else {
                None
            },
            groups: Vec::new(),
        };
    };

    let topology = analyze_proxy_topology(proxies_map, rules_json, mode);

    let (active_leaf_group, active_leaf) = if mode == "direct" {
        (None, Some("直连".to_string()))
    } else if let Some(entry_name) = topology.primary_group_name {
        let chain = resolve_proxy_chain(proxies_map, entry_name, 6);
        let mut full_path = Vec::with_capacity(1 + chain.len());
        full_path.push(entry_name.to_string());
        full_path.extend(chain);
        if full_path.len() >= 2 {
            let leaf_group = full_path[full_path.len() - 2].clone();
            let leaf = full_path[full_path.len() - 1].clone();
            (Some(leaf_group), Some(leaf))
        } else {
            let now = topology
                .selectable
                .get(entry_name)
                .and_then(|g| g.now.clone());
            (Some(entry_name.to_string()), now)
        }
    } else {
        (None, None)
    };

    let all_selectors: Vec<&ParsedGroup<'_>> = topology
        .ordered_names
        .iter()
        .filter_map(|n| topology.selectable.get(n))
        .filter(|g| g.kind == "Selector")
        .collect();

    let selector_names: HashSet<&str> = all_selectors.iter().map(|g| g.name).collect();
    let mut filtered_selectors: Vec<&ParsedGroup<'_>> = all_selectors
        .iter()
        .copied()
        .filter(|g| {
            let is_pure_wrapper = g.name != "GLOBAL"
                && !g.all.is_empty()
                && g.all
                    .iter()
                    .all(|m| m != g.name && selector_names.contains(m.as_str()));
            !is_pure_wrapper
        })
        .collect();

    if mode == "rule" {
        let non_global: Vec<&ParsedGroup<'_>> = filtered_selectors
            .iter()
            .copied()
            .filter(|g| g.name != "GLOBAL")
            .collect();
        if !non_global.is_empty() {
            filtered_selectors = non_global;
        }
    }

    let mut selector_groups = if filtered_selectors.is_empty() {
        all_selectors
    } else {
        filtered_selectors
    };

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
            let is_active_group = active_leaf_group.as_deref() == Some(g.name);
            let preferred_active = if is_active_group {
                active_leaf.as_deref().or(g.now.as_deref())
            } else {
                None
            };
            let chosen_names: Vec<String> = if total_nodes <= MAX_TRAY_NODES_PER_GROUP {
                g.all.clone()
            } else {
                let mut slice: Vec<String> = g
                    .all
                    .iter()
                    .take(MAX_TRAY_NODES_PER_GROUP - 1)
                    .cloned()
                    .collect();
                let active_in_prefix = preferred_active
                    .map(|name| slice.iter().any(|item| item == name))
                    .unwrap_or(true);
                if !active_in_prefix {
                    if let Some(active_name) = preferred_active {
                        if g.all.iter().any(|item| item == active_name) {
                            slice.push(active_name.to_string());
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
        active_leaf_group,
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
            let is_active_group =
                snapshot.active_leaf_group.as_deref() == Some(group.name.as_str());
            let group_title = if is_active_group {
                match snapshot
                    .active_leaf
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(leaf) => format!(
                        "{} · {}",
                        truncate_label(&group.name, 22),
                        truncate_label(leaf, 24)
                    ),
                    None => truncate_label(&group.name, 36),
                }
            } else {
                truncate_label(&group.name, 36)
            };
            let mut group_submenu = SubmenuBuilder::new(app, group_title);

            for node in &group.nodes {
                let item_id = format!("proxy_sel_{counter}");
                counter += 1;
                let checked = is_active_group
                    && snapshot.active_leaf.as_deref() == Some(node.name.as_str());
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
    let state = app.state::<AppState>();
    {
        let mut guard = state
            .tray
            .last_left_click_menu
            .lock()
            .expect("tray left click cache poisoned");
        if *guard == Some(is_lightweight) {
            return;
        }
        *guard = Some(is_lightweight);
    }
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
        let next_key = TrayMenuKey::from_state(&settings, is_lightweight, &snapshot);

        let menu_needs_update = {
            let guard = state
                .tray
                .last_menu_key
                .lock()
                .expect("tray menu key cache poisoned");
            guard.as_ref() != Some(&next_key)
        };

        if menu_needs_update {
            if let Ok((menu, menu_map)) =
                build_tray_menu(app, &settings, is_lightweight, &snapshot)
            {
                state.tray.set_proxy_menu_map(menu_map);
                if tray.set_menu(Some(menu)).is_ok() {
                    let mut guard = state
                        .tray
                        .last_menu_key
                        .lock()
                        .expect("tray menu key cache poisoned");
                    *guard = Some(next_key);
                }
            }
        }

        #[cfg(not(target_os = "macos"))]
        {
            let tooltip = format_tray_tooltip(
                &settings,
                is_lightweight,
                snapshot.active_leaf.as_deref(),
            );
            let should_update = {
                let mut guard = state
                    .tray
                    .last_tooltip
                    .lock()
                    .expect("tray tooltip cache poisoned");
                if guard.as_deref() == Some(tooltip.as_str()) {
                    false
                } else {
                    *guard = Some(tooltip.clone());
                    true
                }
            };
            if should_update {
                let _ = tray.set_tooltip(Some(tooltip));
            }
        }

        sync_tray_interaction_mode(app, is_lightweight);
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
    let initial_key = TrayMenuKey::from_state(&settings, initial_lightweight, &snapshot);
    let (menu, menu_map) = build_tray_menu(app, &settings, initial_lightweight, &snapshot)?;
    state.tray.set_proxy_menu_map(menu_map);
    let icon = Image::from_bytes(include_bytes!("../icons/tray-icon.png"))?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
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
                    enter_lightweight_mode(app);
                }
            }
            "refresh_proxies" => refresh_tray(app),
            id if id.starts_with("proxy_sel_") => {
                let selection = app.state::<AppState>().tray.lookup_proxy_selection(id);
                if let Some((group, node)) = selection {
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let state = handle.state::<AppState>();
                        let settings = load_settings(&state.app_data_dir);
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
                        let steps = match proxies_res {
                            Ok(Ok(proxies_json)) => {
                                let rules_json = rules_res.ok().and_then(|res| res.ok());
                                resolve_selection_cascade(
                                    &proxies_json,
                                    rules_json.as_ref(),
                                    &settings.mode,
                                    &group,
                                    &node,
                                )
                            }
                            _ => vec![(group, node)],
                        };

                        let mut all_ok = true;
                        for (step_group, step_node) in steps {
                            if state.core.select_proxy(&step_group, &step_node).await.is_err() {
                                all_ok = false;
                                break;
                            }
                        }
                        refresh_tray_now(&handle).await;
                        if all_ok {
                            let _ = handle.emit("wisp://state-changed", ());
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
                    state.set_exiting(true);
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

    #[cfg(not(target_os = "macos"))]
    {
        let tooltip = format_tray_tooltip(
            &settings,
            initial_lightweight,
            snapshot.active_leaf.as_deref(),
        );
        builder = builder.tooltip(&tooltip);
        *state
            .tray
            .last_tooltip
            .lock()
            .expect("tray tooltip cache poisoned") = Some(tooltip);
    }

    #[cfg(target_os = "macos")]
    {
        builder = builder.icon_templated(icon);
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    *state
        .tray
        .last_menu_key
        .lock()
        .expect("tray menu key cache poisoned") = Some(initial_key);
    *state
        .tray
        .last_left_click_menu
        .lock()
        .expect("tray left click cache poisoned") = Some(initial_lightweight);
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
        assert_eq!(rule_snap.active_leaf_group.as_deref(), Some("Auto"));
        assert_eq!(rule_snap.active_leaf.as_deref(), Some("HK-01"));
        // Auto is URLTest and GLOBAL is omitted in rule mode, so only Proxy appears
        assert_eq!(rule_snap.groups.len(), 1);
        assert_eq!(rule_snap.groups[0].name, "Proxy");
        assert_eq!(rule_snap.groups[0].nodes[1].delay_ms, Some(42));
        assert_eq!(rule_snap.groups[0].nodes[2].delay_ms, None);

        let global_snap = parse_tray_proxy_snapshot(&proxies, Some(&rules), "global");
        assert_eq!(global_snap.groups[0].name, "GLOBAL");
        assert_eq!(global_snap.groups[1].name, "Proxy");
        assert_eq!(global_snap.active_leaf.as_deref(), Some("HK-01"));

        let direct_snap = parse_tray_proxy_snapshot(&proxies, Some(&rules), "direct");
        assert_eq!(direct_snap.active_leaf_group, None);
        assert_eq!(direct_snap.active_leaf.as_deref(), Some("直连"));
    }

    #[test]
    fn hides_pure_wrapper_groups_and_cascades_selection_to_entry_group() {
        let proxies = serde_json::json!({
            "proxies": {
                "GLOBAL": {
                    "name": "GLOBAL",
                    "type": "Selector",
                    "all": ["Entry", "HK", "JP"],
                    "now": "Entry"
                },
                "Entry": {
                    "name": "Entry",
                    "type": "Selector",
                    "all": ["HK", "JP"],
                    "now": "HK"
                },
                "HK": {
                    "name": "HK",
                    "type": "Selector",
                    "all": ["HK-1"],
                    "now": "HK-1"
                },
                "JP": {
                    "name": "JP",
                    "type": "Selector",
                    "all": ["JP-1", "JP-2"],
                    "now": "JP-1"
                },
                "HK-1": { "name": "HK-1", "type": "Shadowsocks" },
                "JP-1": { "name": "JP-1", "type": "Shadowsocks" },
                "JP-2": { "name": "JP-2", "type": "Shadowsocks" }
            }
        });
        let rules = serde_json::json!({
            "rules": [{ "type": "MATCH", "payload": "", "proxy": "Entry" }]
        });

        let snap = parse_tray_proxy_snapshot(&proxies, Some(&rules), "rule");
        assert_eq!(snap.active_leaf_group.as_deref(), Some("HK"));
        assert_eq!(snap.active_leaf.as_deref(), Some("HK-1"));
        assert_eq!(
            snap.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
            vec!["HK", "JP"]
        );

        assert_eq!(
            resolve_selection_cascade(&proxies, Some(&rules), "rule", "JP", "JP-2"),
            vec![
                ("JP".to_string(), "JP-2".to_string()),
                ("Entry".to_string(), "JP".to_string()),
            ]
        );
        assert_eq!(
            resolve_selection_cascade(&proxies, Some(&rules), "rule", "JP", "JP-1"),
            vec![
                ("JP".to_string(), "JP-1".to_string()),
                ("Entry".to_string(), "JP".to_string()),
            ]
        );
        assert_eq!(
            resolve_selection_cascade(&proxies, Some(&rules), "direct", "JP", "JP-2"),
            vec![("JP".to_string(), "JP-2".to_string())]
        );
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

    #[test]
    fn tray_menu_key_detects_state_and_snapshot_changes() {
        let mut settings = WispSettings::default();
        let snap1 = TrayProxySnapshot::default();
        let key1 = TrayMenuKey::from_state(&settings, false, &snap1);
        let key1_dup = TrayMenuKey::from_state(&settings, false, &snap1);
        assert_eq!(key1, key1_dup);

        let key_lw = TrayMenuKey::from_state(&settings, true, &snap1);
        assert_ne!(key1, key_lw);

        settings.system_proxy = true;
        let key_proxy = TrayMenuKey::from_state(&settings, false, &snap1);
        assert_ne!(key1, key_proxy);

        let mut snap2 = snap1;
        snap2.core_running = true;
        snap2.active_leaf = Some("HK-01".to_string());
        let key_snap = TrayMenuKey::from_state(&WispSettings::default(), false, &snap2);
        assert_ne!(key1, key_snap);
    }
}
