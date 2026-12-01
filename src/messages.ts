import type { EditError, ErrorCode, ModelError, TranscribeErrorCode } from "./types/protocol";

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

export function describeTranscribeError(code: TranscribeErrorCode, file: string | null): string {
  switch (code) {
    case "modelMissing":
      return "Das Sprachmodell fehlt noch. Lade es oben herunter.";
    case "modelBroken":
      return "Das Sprachmodell lässt sich nicht laden. Lade es bitte neu herunter.";
    case "unreadable":
      return file
        ? `„${file}“ lässt sich nicht lesen. Ist es eine Audiodatei?`
        : "Eine Datei lässt sich nicht lesen.";
    case "recognition":
      return "Die Spracherkennung ist mittendrin abgebrochen. Versuch es bitte noch einmal.";
    case "write":
      return "Das Transkript konnte nicht gespeichert werden. Ist der Ordner schreibgeschützt oder die Festplatte voll?";
    case "crashed":
      return "Die Spracherkennung ist unerwartet beendet worden. Vielleicht war nicht genug Arbeitsspeicher frei.";
  }
}

export function describeModelError(error: ModelError): string {
  switch (error) {
    case "network":
      return "Der Download ist abgebrochen. Prüf die Internetverbindung und versuch es noch einmal.";
    case "checksum":
      return "Die heruntergeladene Datei war beschädigt. Versuch es bitte noch einmal.";
    case "write":
      return "Das Modell konnte nicht gespeichert werden. Ist genug Platz auf der Festplatte?";
  }
}

export function describeEditError(error: EditError, file: string | null = null): string {
  switch (error) {
    case "unreadable":
      return file
        ? `„${file}“ lässt sich nicht lesen. Ist es eine Audiodatei, und liegt sie noch dort?`
        : "Eine Datei lässt sich nicht lesen. Liegen alle Spuren noch an ihrem Platz?";
    case "noOutput":
      return "Talkloom findet keine Lautsprecher oder Kopfhörer. Schließ welche an und spiel noch einmal ab.";
    case "playback":
      return "Die Wiedergabe ließ sich nicht starten. Spielt gerade ein anderes Programm exklusiv Ton ab?";
    case "write":
      return "Die Datei konnte nicht gespeichert werden. Ist genug Platz frei? Sonst wähl beim Exportieren einen anderen Ordner.";
    case "cancelled":
      return "Export abgebrochen. Es wurde nichts gespeichert.";
    case "notSaved":
      return "Deine Schnitte konnten nicht gespeichert werden. Ist genug Platz auf der Festplatte frei?";
  }
}
