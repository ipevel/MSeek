import { host } from "nsh";
import { createDesktopFixture } from "./fixture";
import { useOpener } from "./start";

useOpener(() => createDesktopFixture(host.params));
