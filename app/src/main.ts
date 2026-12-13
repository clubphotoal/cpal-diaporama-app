// Police servie localement (aucun CDN, aucune connexion) : Poppins, sous-ensemble latin
// seulement, poids regular, medium et semi-bold.
import "@fontsource/poppins/latin-400.css";
import "@fontsource/poppins/latin-500.css";
import "@fontsource/poppins/latin-600.css";

import "./app.css";
import "./son.css";
import { mount } from "svelte";
import App from "./App.svelte";

const app = mount(App, {
  target: document.getElementById("app")!,
});

export default app;
