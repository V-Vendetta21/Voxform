import '@voxform/ui/tokens.css';
import './app.css';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { connect } from './api';

const root = createRoot(document.getElementById('root')!);
connect(true).then(
  () =>
    root.render(
      <StrictMode>
        <App />
      </StrictMode>,
    ),
  (e) => root.render(<p className="fatal">Voxform could not load its interface: {String(e)}</p>),
);
