import '@tracon/ui/index.css';
import { connectChrome, connectTheme } from '@tracon/ui';
import { mount } from 'svelte';
import App from './App.svelte';
import './style.css';

// Before the first paint: follow the theme of the Tracon interface framing
// this page, or the system when hoja is opened standalone.
connectTheme();
// In Tracon on a phone, take the whole height: the page's end is padded
// clear of the navigation mark (.page-end's inset, in style.css).
connectChrome();

const target = document.getElementById('app');
if (!target) throw new Error('Missing hoja application root');
mount(App, { target });
