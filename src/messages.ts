import type { ErrorCode } from "./types/protocol";

/** What each engine problem means for the person in front of the screen. */
export function describeError(code: ErrorCode): string {
  switch (code) {
    case "unsupported":
      return "Aufnehmen gibt es auf diesem Betriebssystem noch nicht. Es kommt bald.";
    case "audioSystem":
      return "Talkloom erreicht das Audiosystem nicht. Ein Neustart des Rechners hilft meistens.";
    case "write":
      return "Die Aufnahme konnte nicht gespeichert werden. Ist die Festplatte voll?";
    case "repair":
      return "Eine abgebrochene Aufnahme ließ sich nicht retten.";
    case "noSources":
      return "Die gewählten Quellen spielen nicht mehr. Wähle sie neu aus.";
    case "engineRestarted":
      return "Die Aufnahme wurde unterbrochen. Bisher Aufgenommenes ist gesichert.";
  }
}
