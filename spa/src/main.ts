import '@tracon/ui/index.css';
import { mount } from 'svelte';
import App from './App.svelte';
import './style.css';

const target = document.getElementById('app');
if (!target) throw new Error('Missing hoja application root');
mount(App, { target });
