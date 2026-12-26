# Table Definer Desktop App (Beta)

[← README](../README.md) · **English** · [한국어](desktop-app.ko.md)

A Tauri desktop app (`desktop/`) that fills in the same inputs as the CLI through a form and runs it. The app runs the bundled `td-export` CLI and shows its progress log on screen in real time.

![Table Definer main window: connection profiles grouped by environment, output format and folder, export buttons](images/desktop-en.png)

Save your database connections once, group them by environment (prd / stg / dev), and export table definitions for one, several, or all of them in a single click, with no CLI flags to remember. The profiles in the screenshot are sample data.

- **Saved connections**: Saves connection details as profiles. Passwords are stored only in the OS keychain (macOS Keychain, Windows Credential Manager, Linux Secret Service) and never appear in the profile file (`profiles.json`, in the app settings folder).
- **Batch export**: Exports the profiles you check in the list, or all of them, in one go. Profiles run one at a time, and if one fails, the rest continue.
- **Output folder**: To keep profiles that point to the same server from overwriting each other's files, results are saved under `<output folder>/<profile name>/`. The app remembers the last folder you chose. If that folder does not exist when the app starts (it was deleted, or an external disk is missing), the app uses the Downloads folder.
- **Test connection**: The "Test connection" button in the editor checks the connection only, before you save (CLI `--check-connection`, 10-second timeout). It also opens the SSH tunnel as part of the test. If there are 0 target schemas, it shows a warning instead of success.
- **Environment and tags**: Each profile gets an environment (`prd` / `stg` / `dev`, or "unset" if you choose none) and free-form tags (shop, billing, and so on).
- **List**: Each row shows the name, database type, endpoint, port, and tags. The default view groups profiles by environment (prd → stg → dev → unset). Use a group checkbox to select a whole environment, or switch to the "All" view.
- **Run order**: Regardless of the order you selected them in, profiles run in the order prd → stg → dev → unset. Within the same environment, they follow list order.
- **Popups**:
  - The add/edit window does not close when you click outside it. If you have entered anything, it asks for confirmation once when you press Cancel or Esc.
  - The run log window appears only when you export. You cannot close it while a run is in progress, and it does not close automatically when the run ends, so you must click "Close" yourself.
- **Theme**: Follows the OS dark/light setting automatically.
- **SSH tunnel (bastion)**: If you turn on "Use an SSH tunnel (via bastion)" (Korean UI: "SSH 터널 사용") in the editor, the app opens a local port forward with the system `ssh` (OpenSSH) just before the run and closes it afterward.
  - With a tunnel, the profile's Endpoint and Port are the **database address as seen from the bastion**.
  - Authentication: ssh-agent and `~/.ssh/config` (including aliases and ProxyJump), a key file, or an SSH password. The password and key passphrase are stored in the keychain and handed to ssh through `SSH_ASKPASS` at run time. They never appear in command-line arguments.
  - Local port: By default, a free port is assigned automatically on every run, so sessions do not collide. You can also specify a fixed port. The forward is always opened on `127.0.0.1` only.
    - Before assigning a port, the app checks whether it is already in use. It tries to bind to `127.0.0.1`, `0.0.0.0`, `::1`, and `::`, and also tries to connect to `127.0.0.1` and `::1`.
    - Ports that are in use, and ports that other profiles have set as fixed ports, are excluded from automatic assignment.
    - A fixed port is checked the same way, and the run does not start if it is already in use.
  - Host key: A server seen for the first time is trusted automatically and added to `known_hosts` (`StrictHostKeyChecking=accept-new`). If its key changes later, the connection is refused.
  - SSL mode `verify-full` cannot be used with a tunnel. The CLI connects to 127.0.0.1, so the certificate host name does not match. Use `verify-ca` instead.
  - The result file names are the same as for a direct connection, because the original database address is passed through `--source-label`.
  - Verified on macOS with a Docker sshd and MySQL. The behavior of `SSH_ASKPASS` with Windows' built-in OpenSSH has not been verified.

- **Menu and About**
  - macOS app menu: `About Table Definer / Settings… (⌘,) / SSH Connections… / Quit` and so on
  - Windows and Linux: `File > Settings… / SSH Connections…`, `Help > About Table Definer`
  - "About Table Definer" opens an in-app About window. It has the icon, the version (the same number as the CLI), and links to the homepage (rastalion.dev) and GitHub. The same information also appears in small text in the footer at the bottom of the screen. The link addresses are fixed in the app.
- **Settings**
  - Language: 한국어 / English. On first launch it follows the OS language. When you change it, the screen, menus, and app error messages switch immediately. The CLI log lines are not translated.
  - Update check: Compares the latest GitHub release with the app version, and if there is a newer version, opens the release page in the browser.
  - The automatic check at startup is on by default. A badge appears at the right end of the footer only when there is a new version.
  - The only outbound request is to the GitHub API, and no personal information is sent.
  - Releases include desktop installers ([see Install](#install)).
- **SSH Connections**
  - If several databases share the same bastion, save the bastion details once under "SSH Connections…" in the menu.
  - If you choose "Saved connection" in a profile's SSH section, the profile **points to (references)** that connection. When you change the connection details or password, the change applies immediately to every profile that uses it.
  - The local port (automatic or fixed) is set separately for each profile.
  - A connection that a profile is using cannot be deleted.
  - SSH values you entered manually can be added to the list with "Save as new SSH connection".
  - Connection details are stored in `ssh_connections.json` in the app settings folder, and passwords and key passphrases are stored in the keychain (`ssh-conn:<id>`).

## Install

Each release also attaches unsigned Table Definer installers. The version is the same as the CLI.

| Platform | File |
|----------|------|
| macOS (Apple Silicon) | `Table.Definer_<version>_aarch64.dmg` |
| Windows x86_64 | `Table.Definer_<version>_x64_en-US.msi` or `Table.Definer_<version>_x64-setup.exe` |
| Linux x86_64 | `.AppImage`, `.deb`, `.rpm` |

The installers are not code-signed, so the OS warns you on first launch:

- **macOS**: You may see "Table Definer is damaged and can't be opened" or "cannot be verified". Drag the app from the `.dmg` to `Applications`, then remove the quarantine attribute once:

  ```bash
  xattr -dr com.apple.quarantine "/Applications/Table Definer.app"
  ```

  After that, the app opens normally. Do this again after installing each new version. Intel Macs are not built yet.
- **Windows**: When SmartScreen shows "Windows protected your PC", click **More info → Run anyway**.
- **Linux**: Make the AppImage executable with `chmod +x Table.Definer_*.AppImage`, or install the `.deb` / `.rpm` package.

## Verification Scope and Caveats

- For the end-to-end SSH tunnel test, see `tunnel_e2e_against_env` in `desktop/src-tauri/src/tunnel.rs`. Provide the `TD_E2E_*` environment variables (sshd port, user, password, and key; database host and password; the app executable to use as askpass; the CLI path; a temporary known_hosts) and run it with `cargo test --lib -- --ignored tunnel_e2e`. It does not touch your `~/.ssh/known_hosts` or config.

- What was verified on macOS:
  - App build and launch, and real keychain save, read, and delete
  - Running the CLI with the same arguments as the app against Docker MySQL 8.4 and PostgreSQL 18
  - Screen flows (in a browser with a mocked Tauri API)
- The click-through flow of creating profiles and running a batch export in the real app window has not been automatically verified yet.
- On Windows and Linux, CI verifies only the build and unit tests.
- You can check whether each OS's keychain works with `cd desktop/src-tauri && cargo test -- --ignored keychain`.
- On macOS, an unsigned development build may show the keychain access prompt again every time you rebuild.
- An unreachable host takes about 30 seconds to end in failure because of connection retries.
