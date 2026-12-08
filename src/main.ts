import { mount } from 'svelte'
import './lib/theme/fonts.css'
import './lib/theme/tokens.css'
import './lib/theme/base.css'
import App from './App.svelte'
import { toasts } from './lib/stores/toasts.svelte'
import { watchUnexpectedErrors } from './lib/unexpected-errors'

const target = document.getElementById('app')
if (!target) throw new Error('index.html is missing the #app element')

// For the life of the page.
watchUnexpectedErrors(window, toasts)

export default mount(App, { target })
