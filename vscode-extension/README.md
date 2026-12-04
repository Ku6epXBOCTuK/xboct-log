# Xboct Log for VS Code

The extension opens the xboct-log board in an editor tab. It starts the local
server when the server does not answer.

Install the server from the
[releases](https://github.com/Ku6epXBOCTuK/xboct-log/releases) page or with
`npm install -g xboct-log`. Commands and settings are declared in
`package.json`.

`xboctLog.dataDir` is required. Without it, the extension does not start the
server. If `xboctLog.serverUrl` uses a busy port or another Xboct Log instance
with a different `instanceId`, the board shows an error and a Settings button.
The extension reads `<dataDir>/instance.id` locally; the server does not pass
the data folder path.

The copy button on attachment previews uses the OS clipboard, not
`navigator.clipboard`. VS Code gives clipboard permissions only to its own
frames, and the board runs from `http://127.0.0.1`. A page cannot write an image
to the clipboard there. The page prepares the PNG, and the extension host writes
it to the clipboard.
