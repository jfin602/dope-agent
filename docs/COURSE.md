# Learn Rust by building Dope Agent

You write the application code. Codex explains one concept, gives you a small task and clues, then reviews your attempt. Move to the next lesson only when the current result works. The [roadmap](ROADMAP.md) defines the first-version goal.

Each lesson should leave a runnable program. Early lessons use a terminal so you can learn Rust without also debugging audio and desktop UI. Later lessons extend the same program. The checks below are observable outcomes, not instructions to copy a solution.

| Lesson | Small goal | Rust concept | Done when |
| --- | --- | --- | --- |
| 1. Start the app | Create a binary crate that prints a welcome message | Cargo, `main`, `println!` | `cargo run` starts and exits cleanly |
| 2. Read a request | Read one line of text and respond to `quit` | `String`, standard input, `Result`, `match` | A typed request is read; `quit` exits |
| 3. Keep talking | Repeat the text prompt until the user quits | Loops, functions, borrowing | Several requests work in one run; empty input is handled |
| 4. Remember a turn | Store a user request and assistant reply as a pair | `struct`, `Vec`, ownership | The app can show the current session's earlier turns |
| 5. Ask a model | Send one request to a configured local model endpoint | HTTP, JSON, error handling | A typed question gets a model answer; connection failure is clear |
| 6. Carry context | Send relevant prior turns and cap the history | Iterators, references, configuration | Follow-up questions use context without unbounded growth |
| 7. Describe actions | Represent time, open-URL, and save-note requests as typed actions | `enum`, pattern matching, parsing | Each action can be identified without running it |
| 8. Run safe actions | Execute the actions and confirm URL opening and note writes | Modules, `Result`, filesystem and process APIs | Approved actions work; declined actions do nothing |
| 9. Join model and actions | Let the model request only supported typed actions | Deserialization, validation at boundaries | Unsupported or malformed requests are rejected; normal chat still works |
| 10. Record one utterance | Capture a bounded microphone sample on demand | Processes or audio APIs, timeouts, cleanup | A manual trigger records once and stops |
| 11. Transcribe locally | Convert that sample to text with a local speech tool | File or stream handling, fallible operations | The app shows what it heard; missing speech tool is reported |
| 12. Speak a reply | Synthesize and play one answer locally | Reusing modules, process lifecycle | A typed request can produce an audible answer |
| 13. Complete a voice turn | Connect record, transcribe, model/actions, and speech | State transitions, cancellation | One manual voice request gets a spoken answer; cancel works |
| 14. Stay ready | Add wake detection, mute, and an idle listening loop | Long-running state, resource ownership | The app responds after waking and stops listening when muted |
| 15. Add the overlay | Show status and the latest exchange; accept text | Event handling, shared state | Voice and text use the same assistant path |
| 16. Start at login | Run as a user service and recover from missing tools | Shutdown, logging, configuration | It starts after login and stays usable after a recoverable error |
| 17. Finish version one | Document setup and run the roadmap acceptance pass | Integration and focused checks | Every item in the roadmap's acceptance section works on the supported desktop |

## Lesson 1: start the app

Your first task is to create a Rust binary crate in this repository and make it print a short welcome message. Run it with `cargo run`. Keep the existing `.gitignore`, `AGENTS.md`, and `docs` files. If Cargo proposes writing over an existing file, stop and inspect it first.

Clues: a binary crate has a `Cargo.toml` and `src/main.rs`; execution begins in `fn main()`. Cargo can initialize an existing directory. When you have an attempt, show Codex the output of `cargo run` or any error, and we will review it before lesson 2.
