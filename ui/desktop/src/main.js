import { mount } from 'svelte';
import './app.css';
import WallacePane from './WallacePane.svelte';

mount(WallacePane, { target: document.getElementById('app') });
