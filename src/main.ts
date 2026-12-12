import { createApp } from 'vue';
import App from './App.vue';
import { initBackends } from './store/useBackends';
import { initPreferences } from './store/usePreferences';
import { initTheme } from './store/useTheme';
import './styles/main.css';

initTheme();
initPreferences();
void initBackends();
createApp(App).mount('#app');
