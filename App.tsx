import { mount } from "nsh";
import { createNativeSyncGateway } from "./src/adapters/syncGateway";
import { MiluDeerApp } from "./src/presentation/MiluDeerApp";

mount(() => <MiluDeerApp gateway={createNativeSyncGateway()} />);
