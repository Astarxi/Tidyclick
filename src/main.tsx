import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import App from './App';
import { getLang } from './lib/i18n';
import { watchKeyNav } from './lib/keynav';
import './styles.css';

document.documentElement.lang = getLang() === 'zh' ? 'zh-CN' : 'en';
watchKeyNav();

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
