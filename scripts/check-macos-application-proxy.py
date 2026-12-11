"""Run real routing checks only on disposable Apple CI hosts, never a user's Mac."""
import json, os, pathlib, platform, plistlib, shutil, socket, subprocess, sys, tempfile, uuid

assert platform.system() == 'Darwin'
assert os.environ.get('CI') == 'true'
assert os.environ.get('NODECLOAK_ALLOW_MAC_TUN_TESTS') == '1'
artifacts = [json.loads(line) for line in pathlib.Path(sys.argv[1]).read_text().splitlines()]
programs = [a['executable'] for a in artifacts if a.get('reason') == 'compiler-artifact' and a.get('profile', {}).get('test') and a.get('executable') and a.get('target', {}).get('name') == 'nodecloak_lib']
assert len(programs) == 1, programs
program = pathlib.Path(programs[0]).resolve()
subprocess.run(['/usr/bin/codesign', '--force', '--sign', '-', str(program)], check=True)
subprocess.run(['/usr/bin/codesign', '--verify', '--strict', str(program)], check=True)
core_arch='arm64' if platform.machine()=='arm64' else 'x64'
env=dict(os.environ,NODECLOAK_TEST_SINGBOX=str(pathlib.Path(f'.tools/singbox/darwin-{core_arch}/sing-box').resolve()))
subprocess.run([str(program),'installed_core_accepts_application_configs_without_network_changes','--ignored','--nocapture','--test-threads=1'],check=True,timeout=60,env=env)
subprocess.run([str(program), 'local_audit_tokens_reject_a_different_executable_before_config', '--ignored', '--nocapture', '--test-threads=1'], check=True, timeout=60)
vendor_result = None
if os.environ.get('NODECLOAK_VERIFY_VENDOR_LAYOUTS') == '1':
    # Independent read-only evidence must not prevent the routing diagnostics.
    # Preserve the failure and fail the gate after both sets have run.
    vendor_result = subprocess.run([sys.executable,'scripts/check-macos-vendor-layouts.py',str(program)],timeout=900)
with tempfile.TemporaryDirectory(prefix='nodecloak-native-package-') as temporary:
    bundle = pathlib.Path(temporary).resolve() / 'NodeCloak Native Checks.app'
    executable = bundle / 'Contents/MacOS/native-checks'
    executable.parent.mkdir(parents=True)
    shutil.copy2(program, executable)
    (bundle / 'Contents/Info.plist').write_bytes(plistlib.dumps({'CFBundleIdentifier':'com.nodecloak.native-checks','CFBundleExecutable':'native-checks','CFBundlePackageType':'APPL','CFBundleVersion':'1'}))
    nested = bundle / 'Contents/Helpers/tool'
    nested.parent.mkdir()
    # Do not copy SIP filesystem flags from a system executable.
    shutil.copyfile('/usr/bin/true',nested)
    nested.chmod(0o755)
    subprocess.run(['/usr/bin/codesign','--force','--sign','-',str(nested)],check=True)
    subprocess.run(['/usr/bin/codesign', '--force', '--sign', '-', str(bundle)], check=True)
    subprocess.run(['/usr/bin/codesign', '--verify', '--strict', str(bundle)], check=True)
    for check in ['local_audit_tokens_reject_a_different_executable_before_config', 'native_macos_bootstrap_rejects_changed_and_external_files', 'native_macos_application_proxy_routes_and_recovers_owned_network']:
        subprocess.run([str(executable), check, '--ignored', '--nocapture', '--test-threads=1'], check=True, timeout=600)
    # The hosted runner cannot approve the System Settings dialog. Register a
    # disposable socket-activated job through launchctl and exercise the same
    # service entry point and session transport used after SMAppService approval.
    sudo = ['/usr/bin/sudo', '-n']
    root = pathlib.Path(subprocess.check_output(
        [*sudo, '/usr/bin/mktemp', '-d', '/private/var/run/nodecloak-ap-test.XXXXXXXX'],
        text=True,
    ).strip())
    assert root.parent == pathlib.Path('/private/var/run') and root.name.startswith('nodecloak-ap-test.')
    label = f'com.nodecloak.ap.test.{uuid.uuid4().hex}'
    # Use a distinct pathname outside the root-owned, mode-0700 test bundle directory.
    endpoint = root.parent / (root.name + '.sock')
    service = f'system/{label}'
    try:
        installed = root / 'Fixture.app'
        subprocess.run([*sudo, '/usr/bin/ditto', str(bundle), str(installed)], check=True)
        subprocess.run([*sudo, '/usr/sbin/chown', '-Rh', '-P', 'root:wheel', str(installed)], check=True)
        configuration = pathlib.Path(temporary) / 'app-proxy-test.plist'
        configuration.write_bytes(plistlib.dumps({
            'Label': label,
            'ProgramArguments': [
                str(installed / 'Contents/MacOS/native-checks'), '--exact',
                'app_proxy::macos::native_checks::registered_root_service_entry',
                '--ignored', '--nocapture',
            ],
            'Sockets': {'Control': {'SockPathName': str(endpoint), 'SockPathMode': 0o666}},
            'ThrottleInterval': 1,
            'AbandonProcessGroup': False,
            'StandardErrorPath': str(root / 'stderr.log'),
        }))
        plist = root / 'job.plist'
        subprocess.run([*sudo, '/usr/bin/install', '-m', '644', str(configuration), str(plist)], check=True)
        subprocess.run([*sudo, '/bin/launchctl', 'bootstrap', 'system', str(plist)], check=True)
        with socket.socket(socket.AF_UNIX) as unrelated:
            unrelated.settimeout(10)
            unrelated.connect(str(endpoint))
            assert unrelated.recv(1) == b'', 'unrecognized client was not rejected'
        subprocess.run([
            str(executable), 'native_macos_registered_service_reuses_authorization_after_stop',
            '--ignored', '--nocapture', '--test-threads=1',
        ], check=True, timeout=200, env=dict(os.environ, NODECLOAK_TEST_SERVICE_SOCKET=str(endpoint)))
        subprocess.run([*sudo, '/bin/launchctl', 'print', service], check=True, stdout=subprocess.DEVNULL)
    finally:
        subprocess.run([*sudo, '/bin/cat', str(root / 'stderr.log')], check=False)
        subprocess.run([*sudo, '/bin/launchctl', 'bootout', service], check=False)
        subprocess.run([*sudo, '/bin/rm', '-f', str(endpoint)], check=True)
        subprocess.run([*sudo, '/bin/rm', '-r', str(root)], check=True)
print('Mac process routing, peer identity and owned network teardown passed.')
if vendor_result is not None:
    vendor_result.check_returncode()
