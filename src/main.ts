import { createApp } from 'vue';
import App from './App.vue';
import { initBackends } from './composables/useBackends';
import { initPreferences } from './composables/usePreferences';
import { initTheme } from './composables/useTheme';
import './styles/main.css';

initTheme();
initPreferences();
initBackends();
createApp(App).mount('#app');
