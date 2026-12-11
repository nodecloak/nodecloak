export const servicePlistName = 'com.nodecloak.application-proxy.plist';

export function servicePlist(teamId) {
  if (!/^[A-Z0-9]{10}$/.test(teamId ?? '')) {
    throw new Error('A valid Apple Developer Team ID is required for the application proxy service');
  }
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.nodecloak.application-proxy</string>
  <key>BundleProgram</key>
  <string>Contents/MacOS/nodecloak</string>
  <key>ProgramArguments</key>
  <array>
    <string>nodecloak</string>
    <string>--nodecloak-app-proxy-service</string>
  </array>
  <key>SpawnConstraint</key>
  <dict>
    <key>validation-category</key>
    <integer>6</integer>
    <key>signing-identifier</key>
    <string>com.nodecloak</string>
    <key>team-identifier</key>
    <string>${teamId}</string>
  </dict>
  <key>Sockets</key>
  <dict>
    <key>Control</key>
    <dict>
      <key>SockPathName</key>
      <string>/private/var/run/com.nodecloak.application-proxy.sock</string>
      <key>SockPathMode</key>
      <integer>438</integer>
    </dict>
  </dict>
  <key>ThrottleInterval</key>
  <integer>1</integer>
  <key>AbandonProcessGroup</key>
  <false/>
</dict>
</plist>
`;
}
