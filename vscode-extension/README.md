# Xboct Log for VS Code

The extension is a thin shell. It opens the xboct-log board in an editor tab
from the address in `xboctLog.serverUrl`.

The server runs outside the editor as an operating system service. Start, stop
and install the server outside VS Code. Install a release from the
[releases](https://github.com/Ku6epXBOCTuK/xboct-log/releases) page.

`xboctLog.serverUrl` is the only setting. The default is
`http://127.0.0.1:45881`. When `/api/health` does not answer with the xboct-log
report, the tab shows an offline screen. From there, check the server again,
open the address in the default browser, or change the address in settings.

The extension serves the board from a local gateway on `127.0.0.1` and forwards
its HTTP traffic to `xboctLog.serverUrl`. When the server requires an account,
sign in on the board login page. The session token is stored in VS Code secret
storage under the server origin and is reused after a restart. Signing out on
the board clears the stored token.

The copy button on attachment previews uses the OS clipboard, not
`navigator.clipboard`. VS Code gives clipboard permissions only to its own
frames, and the board runs from `http://127.0.0.1`. A page cannot write an image
to the clipboard there. The page prepares the PNG, and the extension host writes
it to the clipboard.
