# VN Creator

Ein Visual Novel Studio & Player, das es erlaubt, interaktive Geschichten (Visual Novels) zu erstellen und zu spielen. Entwickelt in Rust mit `egui` / `eframe`.

Zusätzlich verfügt VN Creator über einen integrierten **Model Context Protocol (MCP) Server**, womit KI-Assistenten (wie Claude, Cursor, Antigravity etc.) Visual Novel Kapitel erstellen, bearbeiten, validieren, Medien verwalten und direkt im Player oder Editor starten können.

---

## Features

- **Projekt-Studio (`project.json`):** Visuelle Verwaltung von Projekttitel, Kapitel-Liste (inkl. Scan & Direktstart in Editor/Player), Standard-Theme, Charakter-Registry (inkl. `name_color`, `voice_profile`, `default_sprite` & `expressions`), **Bundle-Export** sowie **KI-Produktions-Tab (`🎙 Produktion (KI)`)** mit Voice-Skript-Export und Fehlende-Assets-Liste.
- **Editor:** Erstelle Kapitel, Dialoge, Charaktere (inkl. optionaler Rahmen-Bilder via `character_frame_image`, `expression`, `position` & Schnellauswahl aus `project.json`), Übergänge (`Fade`, `Instant`, `FadeToBlack`), Bildschirm-Effekte (`Shake`, `FlashWhite`, `FlashRed`), Variablen/Bedingungen, Entscheidungen und Folgekapitel — inkl. **echtem `Speichern` / `Speichern unter...`**, **Suche & Typ-Filter**, **Kapitel-Wechsler**, **Undo/Redo**, **Duplizieren**, **Live-Validierung**, **Live-Story-Graph-Inspektor** und **„▶ Ab dieser Aktion testen“**.
- **Player:** Spiele deine erstellten Kapitel ab, inkl. Text-Animationen, Szenenübergängen, Bildschirm-Effekten, **Multi-Charakter-Bühne (3+)** mit individuellen Fades, Audio (Musik, Voice, SFX), Variablen & bedingten Choices, **Quick-Save/Load (`F5`/`F9`) & 3 Save-Slots**, **Klick-zum-Weiterlesen**, **Auto-Read**, **Skip-Modus** sowie 16:9-Querformat und 9:16-Portrait/Hochformat.
- **Settings:** Anpassbare Tastenkürzel und globale Lautstärke.
- **Hilfe:** Integriertes Hilfesystem.
- **MCP Server (KI-Integration):** Standardisierter MCP-Server (JSON-RPC über stdio) zur vollständigen Steuerung des Studios durch KI-Agenten.
- **CLI-Startoptionen:** Starte direkt in den Player oder Editor mit bestimmten Kapiteln.

---

## Bauen & Starten

Stelle sicher, dass [Rust und Cargo](https://rustup.rs/) installiert sind.

### GUI-Modus (Standard)
```bash
cargo run --release
```

### CLI-Optionen
```bash
# Player direkt mit einem Kapitel starten
cargo run -- --player test_chapter.json
# oder kurz:
cargo run -- test_chapter.json

# Editor direkt starten (optional mit vorausgewähltem Kapitel)
cargo run -- --editor test_chapter.json
cargo run -- --editor

# Player direkt im 9:16 Hochformat (Portrait) starten
cargo run -- --player test_chapter.json --portrait
# oder kurz:
cargo run -- --player test_chapter.json -v

# MCP Server starten (stdio)
cargo run -- --mcp

# Hilfe anzeigen
cargo run -- --help
```

---

## Model Context Protocol (MCP) Integration

VN Creator kann direkt als MCP-Server in MCP-kompatiblen Clients (Claude Desktop, Cursor, Antigravity, etc.) eingebunden werden.

### Konfigurationsbeispiel (`claude_desktop_config.json` / `mcpServers`)

```json
{
  "mcpServers": {
    "vn-creator": {
      "command": "cargo",
      "args": ["run", "--release", "--", "--mcp"],
      "cwd": "D:\\Rust Projects\\VN_Creator"
    }
  }
}
```

Oder direkt mit dem kompilierten Binary:

```json
{
  "mcpServers": {
    "vn-creator": {
      "command": "D:\\Rust Projects\\VN_Creator\\target\\release\\VN_Creator.exe",
      "args": ["--mcp"],
      "cwd": "D:\\Rust Projects\\VN_Creator"
    }
  }
}
```

### Verfügbare MCP Tools (21 Tools)

| Tool | Beschreibung | Parameter |
|---|---|---|
| `list_chapters` | Durchsucht das Projektverzeichnis nach `.json`-Kapiteln und liefert Metadaten (Titel, Aktionen, Charaktere, Choices). | `directory` *(optional)* |
| `read_chapter` | Liest ein Kapitel ein und liefert die JSON-Struktur sowie eine lesbare Szenenübersicht (Outline). | `path` *(erforderlich)*, `outline_only` *(optional)* |
| `create_chapter` | Erstellt ein neues Kapitel mit Titel, Theme und initialen Aktionen. | `path`, `title`, `theme`, `actions`, `overwrite` |
| `save_chapter` | Speichert oder überschreibt ein komplettes Chapter-Objekt als formatierte JSON. | `path`, `chapter`, `overwrite` |
| `add_actions` | Fügt Aktionen (Dialoge, Choices, Labels, Sprünge, Musik, `LoadChapter`) am Ende oder an einer Position ein. | `path`, `actions`, `insert_at` |
| `update_action` | Aktualisiert eine einzelne Aktion an einem 0-basierten Index inkl. Validierungs-Zusammenfassung. | `path`, `index`, `action` |
| `delete_actions` | Löscht eine oder mehrere Aktionen ab `start_index`. | `path`, `start_index`, `count` *(optional)* |
| `replace_actions` | Ersetzt atomar einen Bereich von Aktionen durch eine neue Aktionsliste. | `path`, `start_index`, `delete_count`, `actions` |
| `get_story_graph` | Analysiert Labels, Choices, Jumps, Folgekapitel, unerreichbare Aktionen und Enden per BFS. | `path` *(erforderlich)* |
| `validate_chapter` | Prüft Kapitel (inkl. `project.json`-Ausdrücken) auf ungültige Sprungziele, Zyklen, Labels, Assets und liefert Metriken. | `path` oder `chapter` |
| `get_project` | Liest das Projekt-Manifest (`project.json`) inkl. Charakter-Registry & Ausdrücken. | `path` *(optional)* |
| `save_project` | Speichert oder aktualisiert das Projekt-Manifest (`project.json`). | `path` *(optional)*, `project` |
| `upsert_character` | Legt ein Charakterprofil (Ausdrücke, Name-Farbe, `voice_profile`) an oder aktualisiert es nach `id`. | `project_path` *(optional)*, `character` |
| `list_assets` | Listet alle Medien in `assets/` auf (Hintergründe, Charakter-Sprites, Rahmen-Bilder, Musik, SFX, Stimmen). | `category` *(all, backgrounds, characters, frames, music, voices, sfx)* |
| `import_asset` | Kopiert eine Bild- oder Audiodatei innerhalb des Workspaces in den passenden `assets/`-Ordner (inkl. Dateiendungs-Prüfung). | `source_path`, `category`, `target_name` *(optional)*, `overwrite` *(optional)* |
| `bind_voice_lines` | Ordnet mehreren `Dialogue`-Aktionen gesammelt Voice-Audio-Dateien zu (oder entfernt sie mit `null`). | `path`, `bindings` |
| `export_bundle` | Exportiert ein spielbares Bundle (Startkapitel + erreichbare Folgekapitel, optional `project.json`, referenzierte Assets & Executable). | `output_dir`, `entry_chapter` *(opt.)*, `project_path` *(opt.)*, `include_project`, `include_executable` |
| `get_production_plan` | Erstellt einen KI-Produktionsplan: Voice-Skript inkl. `voice_profile` aus `project.json`, empfohlenen Voice-Dateipfaden (`ready_for_bind_voice_lines`) & fehlenden Medien-Assets. | `path` *(erforderlich)*, `project_path` *(opt.)*, `only_missing_voices` *(opt.)* |
| `launch_player` | Startet den VN-Player in einem neuen Fenster mit dem angegebenen Kapitel zur sofortigen Vorschau. | `path` *(erforderlich)* |
| `launch_editor` | Startet den VN-Editor in einem neuen Fenster (optional mit Kapitel). | `path` *(optional)* |
| `get_settings` | Liefert die aktuellen Einstellungen der App (Lautstärken, Shortcuts). | *(keine)* |

### Projekt-Manifest (`project.json`), Charakter-Ausdrücke, Variablen & `LoadChapter`
- Im optionalen `project.json` lassen sich `title`, `start_chapter`, `default_theme`, `chapters` und `characters` (mit `id`, `display_name`, `name_color`, `default_sprite`, `expressions`, `voice_profile`) zentral pflegen.
- `ShowCharacter` unterstützt neben `image_path` das optionale Feld `expression`, das über `project.json` automatisch auf den passenden Sprite aufgelöst wird.
- **Story-Variablen & Bedingungen:** `SetVar`, `AddVar`, `JumpIf` und optionale `condition`-Einträge an `ChoiceOption` ermöglichen echte verzweigte Geschichten (Flags, Punkte, Texte); Variablen werden in Savegames und über `LoadChapter` hinweg erhalten.
- `LoadChapter { chapter_path }` ermöglicht mehrteilige Geschichten mit nahtlosem Kapitelwechsel (inkl. Schleifen-Schutz im Player).

### MCP Resources & Prompts
- **Resources:** `vn://chapter/<dateiname>` sowie `vn://project/project.json` – Ermöglicht MCP-Clients das direkte Einsehen gespeicherter Kapitel und des Projekt-Manifests.
- **Prompts:** 
  - `create_vn_scene`: Strukturierter Prompt zur Generierung vollständiger Visual Novel Szenen inkl. Charakter-Ausdrücken & Voice-Binding.
  - `review_and_fix_chapter`: Prompt zur Analyse (Validator + Story-Graph) und gezielten Korrektur mit feingranularen Edit-Tools.
  - `produce_voiced_chapter`: End-to-End-Produktionsleitfaden für ein vertontes Kapitel.

---

## Ordnerstruktur

- `src/models.rs`: Datenmodell (`Chapter`, `Action`, `Theme`, `SaveState`).
- `src/player/`: Modularer GUI-Player (`mod.rs`, `state.rs`, `audio.rs`, `render.rs`, `tests.rs`) mit Text-Animationen, Audio und Verzweigungen.
- `src/editor.rs`: Visueller Kapitel-Editor mit Datei-/Audio-Browser, Live-Validierung und Story-Graph-Inspektor.
- `src/project_editor.rs`: Projekt-Studio UI für `project.json` (Kapitel-Liste, Charakter-Registry & Ausdrücke, Bundle-Export, KI-Produktions-Tab).
- `src/mcp/`: Integrierter Model Context Protocol Server (`mod.rs`, `protocol.rs`, `validation.rs`, `tools/{mod,schemas,chapters,project,assets,export,tests}.rs`).
- `assets/`: Medienordner für Bilder (`pictures/backgrounds`, `pictures/characters`, `pictures/frames`) und Audio (`audio/music`, `audio/voices`, `audio/sfx`).

---

## Lizenz
Dieses Projekt ist unter der MIT-Lizenz lizenziert - siehe die [LICENSE](LICENSE) Datei für Details.
