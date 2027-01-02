# Desktop signing

Build with tools/pack.sh first. It recreates dist, so run it before signing. Always calculate release checksums after signing.

## macOS

Enroll in the Apple Developer Program and install a Developer ID Application certificate with its private key in your login keychain. Install Xcode and configure a notarytool keychain profile interactively. Keep passwords and credentials out of the repository.

```sh
security find-identity -v -p codesigning
xcrun notarytool store-credentials SoundPad
tools/sign-macos.sh "Developer ID Application: Your Name (TEAMID)" SoundPad
```

Use the exact identity from the first command. The script signs a copy, submits it to Apple, staples and verifies the ticket, and creates a separate archive ending in -macOS-notarized.zip. Publish that archive only after a successful run. See [Apple’s notarization workflow](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow).

## Windows

Obtain a trusted Authenticode code signing certificate or use a managed signing service. On Windows, install the Windows SDK and your provider's signing client. Extract the Windows ZIP to a fresh directory and sign SoundPad.exe before repackaging the entire SoundPad folder with its licence files.

For a certificate visible in the current user's certificate store, run these commands from the extracted directory in a Developer PowerShell. Substitute your actual certificate thumbprint and your provider's RFC 3161 timestamp URL. Managed services may require their own signing command.

```powershell
signtool sign /sha1 CERTIFICATE_THUMBPRINT /fd SHA256 /tr TIMESTAMP_URL /td SHA256 .\SoundPad\SoundPad.exe
signtool verify /pa /v .\SoundPad\SoundPad.exe
```

After successful verification create a new ZIP and record its SHA-256 checksum. See [Microsoft SignTool](https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool).

## SteamOS

The current standalone archive needs no platform signing certificate. Publish the final archive checksum alongside the download.
