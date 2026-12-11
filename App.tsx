import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { HomePage } from "./src/presentation/pages/HomePage";

mount(() => (
  <Window
    id="main"
    title="Milu Deer"
    defaultSize={{ width: 960, height: 660 }}
  >
    {HomePage}
  </Window>
));
