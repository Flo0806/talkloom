// Installs the fake backend before the real app boots.
import { installBackend } from "./backend";

installBackend();
await import("../../src/main");
