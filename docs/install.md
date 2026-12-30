# Install and launch

End users install Entaxis Agents from prebuilt release tarballs. No build tools
are needed. Developers who want to build from source should go to
[Developing](developing.md).

## Supported platforms

- **Linux x86_64** — `entaxis` (GPU window, needs a graphical session and a
  wgpu adapter) and `entaxis --tui` / `entaxis-tui` (terminal). The
  `entaxis-window` and `entaxis-chat` commands remain aliases.
- **macOS Apple Silicon** — prebuilt tarball from the releases page.
- **macOS Intel** — prebuilt tarball from the releases page.
- **Windows with WSL2** — run the Linux x86_64 tarball inside a WSL2 Linux
  distribution (for example Ubuntu). Set your API key in the WSL shell and start
  the clients from a WSL terminal. The window client needs a graphical session
  such as WSLg; otherwise use `entaxis-chat`.

## Download

1. Open the releases page:
   <https://github.com/entaxis/agents/releases/latest>
2. Download the tarball that matches your platform: Linux x86_64, macOS Apple
   Silicon or macOS Intel.
3. Extract it and keep the extracted files together:

   ```sh
   tar -xzf <downloaded-tarball>
   ```

4. Add the extracted folder (the one containing `entaxis-chat` and
   `entaxis-window`) to your `PATH`, or symlink the client binaries into a
   folder that is already on your `PATH`:

   ```sh
   mkdir -p ~/.local/bin
   ln -sf "$PWD/<extracted-folder>/entaxis-window" ~/.local/bin/entaxis
   ln -sf "$PWD/<extracted-folder>/entaxis-chat" ~/.local/bin/entaxis-tui
   ```

   Make sure `~/.local/bin` is on your `PATH`. The install script also creates
   `entaxis-window` and `entaxis-chat`, which remain aliases.
5. Check that the client is found:

   ```sh
   command -v entaxis
   command -v entaxis-tui
   ```

## Set a provider API key

Export the key for the model provider you want to use:

```sh
export OPENROUTER_API_KEY=sk-or-...
# or
export ANTHROPIC_API_KEY=...
# or
export OPENAI_API_KEY=...
```

Add the export to your shell profile (`~/.bashrc`, `~/.zshrc` or equivalent) to
keep it across sessions. Keep credentials out of workspaces the agent can read.
The local gateway owns provider credentials; clients and confined tools see only
model aliases, never keys.

## Launch with no flags

From the project folder you want to work in:

```sh
entaxis .           # GPU window
entaxis --tui .     # terminal (same as: entaxis-tui .)
```

`entaxis-window` and `entaxis-chat` remain aliases for the GPU window and
terminal. Both clients start in Native mode in that folder and ask before
changing files. If the local gateway is not running, the client starts it
automatically. The window shows the same chat with mouse and GPU rendering; the
terminal client is the lighter option for SSH and WSL sessions. Pass a different
folder instead of `.` to open that project.

Inside a session, `/workspace <path>` switches to another project and
`/browse <url>` fetches a web page as Markdown.

The copy installed outside a checkout opens without the repository's workspace
tools. Pass your project folder as the path so the client works in your
workspace.

## Next steps

- [Clients](clients.md) — chat basics, reviewed edits and commands.
- [Confinement and MCP](confinement-mcp.md) — workspace confinement and tools.
- [Parallel batch](batch.md) — run many workers from one manifest.
