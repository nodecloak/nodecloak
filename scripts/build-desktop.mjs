import {spawnSync} from 'node:child_process';
import {mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {projectRoot,releaseVersion,desktopBundles} from './release-utils.mjs';
import {servicePlist, servicePlistName} from './macos-proxy-service.mjs';
releaseVersion();
const notarizedMac=process.platform==='darwin' && process.env.MACOS_NOTARIZE==='true';
const signed=Boolean(process.env.RELEASE_TAG) || notarizedMac;
if(signed && !process.env.TAURI_SIGNING_PRIVATE_KEY) throw new Error('Signed releases require the repository TAURI_SIGNING_PRIVATE_KEY secret');
const args=['scripts/tauri.mjs','build','--bundles',desktopBundles()];
// The notarized Mac updater is created from the final stapled application.
if(!signed || notarizedMac) args.push('--config','src-tauri/tauri.ci.json');
let directory;
try {
  if (notarizedMac) {
    const plist = servicePlist(process.env.APPLE_TEAM_ID);
    directory = mkdtempSync(join(tmpdir(), 'nodecloak-proxy-service-'));
    const source = join(directory, servicePlistName);
    writeFileSync(source, plist);
    args.push('--config', JSON.stringify({
      bundle: {macOS: {files: {[`Library/LaunchDaemons/${servicePlistName}`]: source}}}
    }));
  }
  const result=spawnSync(process.execPath,args,{cwd:projectRoot,stdio:'inherit'});
  if(result.error) throw result.error;
  process.exitCode=result.status ?? 1;
} finally {
  if (directory) rmSync(directory, {recursive:true,force:true});
}
