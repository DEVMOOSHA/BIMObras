# obras-conta

BIMObras only (this fork): signing in with an Obras account (obras.eng.br), which the program needs to run, as InfraObras does.
One of the crates that reach the network ([the rule](../../CLAUDE.md)): `apps/bimcraft`'s `main` starts it
(`EmSegundoPlano::iniciar`) and `crates/ui-egui` draws it (`conta.rs`: the lock screen, the account in the start page's footer and
the File menu, a newer version published on Obras); the core, the CLI and the MCP server do not depend on it, and a test reads every
manifest (`only_the_desktop_app_can_reach_the_network`). A `BimApp` starts with `conta: None`, never locked, so no test reaches the
network; a test that wants the lock screen gives it a `Conta` over `CofreEmMemoria` and an address nothing answers.

- **Login**: Obras's OAuth 2.1 (its Supabase Auth): the program registers itself once (dynamic client registration), PKCE S256,
  and the browser comes back to `http://127.0.0.1:<port>/callback` (BIMObras: port 53743). The access token stays in memory; the
  refresh token and the last check sit in the system's keychain (`keyring`: Keychain, Credential Manager, keyutils), and
  `conta-obras.json` beside the settings keeps only the client id and the last account's name.
- **Release**: the account is checked (`quem_sou_eu`) at start, after a login and every six hours; offline, the last check holds for
  seven days, and a clock set back does not stretch that. A refused account locks at once.
- **Versions**: `aplicativo_versao` on Obras says whether a newer build is published; the build number comes from `OBRAS_BUILD`,
  which the BIMObras workflow sets at compile time.
- **Development builds only** (`debug_assertions`): `OBRAS_CONTA_TESTE=1` skips the lock, `OBRAS_SERVIDOR` points at another Obras
  (a local one), and `OBRAS_NAVEGADOR` hands the login address to a program instead of the browser (a script that plays the browser in
  end-to-end tests). A release build never reads them.
- The names in the code are Portuguese, as the rest of Obras is. What comes from the network is hostile: a reply that is not what was
  expected is an error said to the user, never a panic.
- `cargo test -p obras-conta` runs in a second; its tests never reach a server (an address nothing answers, a socket on this machine).
