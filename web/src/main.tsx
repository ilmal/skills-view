import './app.css';
import {render} from 'solid-js/web';
import {App} from './views/App.tsx';

const root = document.getElementById('root');
if (root !== null) render(() => <App />, root);
