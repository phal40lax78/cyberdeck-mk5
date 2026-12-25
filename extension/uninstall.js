// VS Code runs this - package.json's vscode:uninstall - once the extension is
// gone for good: at the first VS Code start after its uninstall, in plain
// Node with no vscode module and no window, and never on an update (only
// when no version of the ID is left). It runs a plain chatuninstall through
// the tool folder's loader in every PowerShell setup adds the line to: the
// profile line out, the watcher and the overlay stopped, the folder and
// data/ kept - deleting them is Uninstall everything's, asked for. The folder
// is the one activate last wrote to data/uninstall.json beside this file
// (noteForUninstall in extension.js). VS Code kills a hook still running
// after 5 s, so each PowerShell is started detached and left. Never throws;
// nothing where the folder or its loader is gone - Uninstall everything
// already ran.
const fs = require('fs');
const path = require('path');
const cp = require('child_process');
const setup = require('./setup');

function main(dir) {
    try {
        const note = setup.readJson(path.join(dir, 'data', 'uninstall.json'));
        const folder = note && typeof note.folder === 'string' ? note.folder : '';
        if (!folder || !path.isAbsolute(folder)) return 'no folder';
        const loader = path.join(folder, setup.LOADER);
        if (!fs.existsSync(loader)) return 'no loader in ' + folder;
        // the profile question asked again by a later install of the same version, whose setup would otherwise take the line as there (needsProbe)
        const state = setup._readState(folder);
        if (state.profile === 'yes') { delete state.profile; try { setup._writeState(folder, state); } catch (e) { } }
        const exes = setup._hosts();
        if (!exes.length) return 'no PowerShell';
        for (const exe of exes) {
            // cwd beside the folder: a process whose cwd is in a folder keeps Windows from deleting it - this one's or VS Code's own extension folder
            const p = module.exports._spawn(exe, setup._psArgs(loader, 'chatuninstall -ByExtension *> $null'), { detached: true, stdio: 'ignore', windowsHide: true, cwd: path.dirname(folder) });
            if (p && p.on) p.on('error', () => { });
            if (p && p.unref) p.unref();
        }
        return 'started in ' + exes.length;
    } catch (e) { return 'failed - ' + ((e && e.message) || e); }
}

// VS Code keeps what a hook prints in its shared process's log
if (require.main === module) console.log('chatuninstall: ' + main(__dirname));

module.exports = { _main: main, _spawn: (exe, args, o) => cp.spawn(exe, args, o) };
