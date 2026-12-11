import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import {projectRoot,releaseVersion,verifyReleaseAssets,updaterPackages} from './release-utils.mjs';
if(!process.env.RELEASE_TAG) throw new Error('A version tag is required to publish');
const version=releaseVersion();
const directory=path.join(projectRoot,'release-assets');
const files=verifyReleaseAssets(directory,version);
const names=updaterPackages(version);
const platforms={};
for(const [platform,name] of Object.entries(names)) {
  const signature=fs.readFileSync(path.join(directory,`${name}.sig`),'utf8').trim();
  const decoded=Buffer.from(signature,'base64').toString('utf8');
  if(!decoded.startsWith('untrusted comment:') || !decoded.includes('trusted comment:') || !decoded.includes(`\tversion:${version}`)) throw new Error(`Invalid or mismatched updater signature file: ${platform}`);
  platforms[platform]={url:`https://github.com/nodecloak/nodecloak/releases/download/v${version}/${name}`,signature};
}
// User-facing notices only: no admin features, server internals or build/deployment details.
const releaseNotes=[
  "电脑环境新增 Claude Code 一键清理。确认后清理调试日志和用量统计缓存，保留登录、设置和会话记录。 / Computer Environment can now clear Claude Code debug logs and its usage statistics cache after confirmation. Sign-in, settings and session history are kept.",
  "macOS 14 及以上的应用代理只需首次在系统设置中授权，随后启动和停止无需重复输入管理员密码。 / On macOS 14 and later, approve Application Proxy once in System Settings to start and stop it without re-entering an administrator password.",
  "修复 Firefox 副本切换定位后仍显示上一次坐标的问题。 / Fixed Firefox profiles reporting the previous coordinates after a location change."
];
const manifest={version,notes:releaseNotes.map(note=>`- ${note}`).join('\n'),pub_date:new Date().toISOString(),platforms};
fs.writeFileSync(path.join(directory,'latest.json'),JSON.stringify(manifest,null,2)+'\n');
files.push('latest.json');
const sums=files.map(name=>`${crypto.createHash('sha256').update(fs.readFileSync(path.join(directory,name))).digest('hex')}  ${name}`).join('\n')+'\n';
fs.writeFileSync(path.join(directory,'SHA256SUMS.txt'),sums);
fs.writeFileSync(path.join(projectRoot,'.release-notes.md'),`NodeCloak ${version}\n\n${manifest.notes}\n\n提供 Windows x64 安装版和便携版、macOS Apple Silicon 和 Intel 安装包，以及 Ubuntu x64 deb 和 AppImage。 / Downloads are available for Windows x64 (installer and portable), macOS (Apple Silicon and Intel), and Ubuntu x64 (deb and AppImage).\n`);
console.log(`Verified complete release ${version}; checksums and release notes written.`);
