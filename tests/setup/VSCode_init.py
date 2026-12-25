"""Carry this PC's Claude Code + VS Code work setup to another PC.

Copies only what is yours to keep: rules, settings, hooks, skills, scripts,
output styles, memory, plans, VS Code settings/keybindings/snippets and the
extension list. Leaves out logins (.credentials.json, ~/.ssh, Codex/Gemini
auth, .continue with its API key), caches and per-machine state; log in
again on the new PC.

    python VSCode_init.py                                 # export: pick a folder, get <it>/VSCode_setup.zip
    python VSCode_init.py export E:/setup                 # export to E:/setup.zip, no chat history
    python VSCode_init.py export E:/setup --with-history  # plus transcripts (/resume)
    E:/VSCode_setup/VSCode_init.cmd                       # new PC, after Extract All, as administrator
    E:/VSCode_setup/VSCode_init.cmd --map=D:/Workspace=C:/_Workspace  # repos live elsewhere here
    python VSCode_init.py privacy                         # only the privacy step

Restore uses the folder the script sits in; elsewhere it asks with a dialog.

VSCode_init.cmd installs Python if missing, then runs `restore`. Restore
installs the tools (winget), copies the files back (backing up any it would
overwrite as <name>.pre-restore), rewrites the old home path (C:/Users/<old>)
in settings.json, installs VS Code extensions and npm globals, then runs the
privacy step. Claude keys each project's memory by its repo path, so when the
repos moved (D:/Workspace -> C:/_Workspace) pass --map=OLD=NEW (repeatable)
or that memory never loads; restore names every project whose path is missing
here. MEMORY.md indexes are merged, not overwritten. Then it runs the
privacy step: telemetry opt-out env vars, Windows privacy registry values,
telemetry services off, PlatformIO telemetry off.
Run it with VS Code CLOSED (it holds settings in memory) and elevated, or
the machine-wide (HKLM, service) parts are skipped and every installer asks.
Windows feature updates can reset some values; rerun `privacy` after one.
"""
import ctypes, json, os, re, shutil, subprocess, sys, winreg

HOME = os.path.expanduser("~")
CLAUDE = os.path.join(HOME, ".claude")
VSCODE = os.path.join(HOME, "AppData", "Roaming", "Code", "User")

# ~/.claude items worth moving; everything else there is cache or machine state.
CLAUDE_ITEMS = ["CLAUDE.md", "settings.json", "ollama.md", "hooks", "skills",
                "output-styles", "scripts", "memory", "plans"]
VSCODE_ITEMS = ["settings.json", "keybindings.json", "snippets"]
SKIP_DIRS = {"__pycache__", "data", ".venv", "venv", "node_modules"}
# Other tools' config files holding telemetry opt-outs; their auth files stay behind.
OTHER_FILES = [".codex/config.toml"]
# Opt-outs that live in the Windows user environment, not in any file.
TELEMETRY_ENV = {"DOTNET_CLI_TELEMETRY_OPTOUT": "1", "POWERSHELL_TELEMETRY_OPTOUT": "1"}

# winget IDs of the work tools, with extra install args. Node comes before
# the npm globals and VS Code before the extensions, both installed later.
WINGET_PACKAGES = [
    ("Git.Git", []),
    ("GitHub.cli", []),
    ("Microsoft.VisualStudioCode", []),
    ("OpenJS.NodeJS.LTS", []),
    ("Tailscale.Tailscale", []),
    ("Rustlang.Rustup", []),
    ("Microsoft.DotNet.SDK.10", []),
    ("Microsoft.DotNet.SDK.9", []),
    ("Microsoft.DotNet.DesktopRuntime.8", []),
    ("Microsoft.PowerShell", ["--location", r"C:\pwsh7"]),  # where Claude's memory expects pwsh 7
]
# Not on winget, or behind a vendor login: printed as a to-do instead.
MANUAL_INSTALLS = ["IAR Embedded Workbench for Arm", "STM32CubeMX", "STM32CubeProgrammer",
                   "nRF Command-Line Tools", "nRF Connect for Desktop", "SEGGER J-Link"]

# Installs Python when missing, then runs the restore from the same folder.
# `python --version` fails on the Microsoft Store stub, unlike `where python`.
# goto, not a ( ) block: "Program Files (x86)" in %PATH% would close the block.
BOOTSTRAP_CMD = r"""@echo off
python --version >nul 2>&1 && goto run
winget install -e --id Python.Python.3.12 --scope user --accept-package-agreements --accept-source-agreements --override "/quiet InstallAllUsers=0 PrependPath=1"
set "PATH=%LOCALAPPDATA%\Programs\Python\Python312;%LOCALAPPDATA%\Programs\Python\Python312\Scripts;%PATH%"
:run
python "%~dp0VSCode_init.py" restore %*
pause
"""

HKCU, HKLM = winreg.HKEY_CURRENT_USER, winreg.HKEY_LOCAL_MACHINE
CDM = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager"
SEARCH = r"Software\Microsoft\Windows\CurrentVersion\SearchSettings"
# Windows privacy values as set on the old PC (Windows 11 Home, 2026-11-03).
# Home clamps diagnostic data to "Required" whatever AllowTelemetry says.
WINDOWS_PRIVACY = [
    (HKLM, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection", "AllowTelemetry", 0),
    (HKLM, r"SOFTWARE\Policies\Microsoft\Windows\DataCollection", "AllowTelemetry", 0),
    (HKCU, r"Software\Microsoft\Windows\CurrentVersion\Privacy", "TailoredExperiencesWithDiagnosticDataEnabled", 0),
    (HKCU, r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", 0),
    (HKCU, r"Software\Microsoft\Siuf\Rules", "NumberOfSIUFInPeriod", 0),
    (HKCU, r"Software\Microsoft\Input\TIPC", "Enabled", 0),
    (HKCU, r"Software\Microsoft\InputPersonalization", "RestrictImplicitInkCollection", 1),
    (HKCU, r"Software\Microsoft\InputPersonalization", "RestrictImplicitTextCollection", 1),
    (HKCU, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "Start_TrackProgs", 0),
    (HKCU, r"Control Panel\International\User Profile", "HttpAcceptLanguageOptOut", 1),
    (HKCU, CDM, "SubscribedContent-338393Enabled", 0),
    (HKCU, CDM, "SubscribedContent-353694Enabled", 0),
    (HKCU, CDM, "SubscribedContent-353696Enabled", 0),
    (HKCU, CDM, "SubscribedContent-338389Enabled", 0),
    (HKCU, CDM, "SystemPaneSuggestionsEnabled", 0),
    (HKCU, CDM, "SilentInstalledAppsEnabled", 0),
    (HKCU, r"Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement", "ScoobeSystemSettingEnabled", 0),
    (HKCU, SEARCH, "IsDynamicSearchBoxEnabled", 0),
    (HKCU, SEARCH, "IsMSACloudSearchEnabled", 0),
    (HKCU, SEARCH, "IsAADCloudSearchEnabled", 0),
    (HKCU, r"Software\Policies\Microsoft\Windows\Explorer", "DisableSearchBoxSuggestions", 1),
    (HKLM, r"SOFTWARE\Policies\Microsoft\Windows\System", "PublishUserActivities", 0),
    (HKLM, r"SOFTWARE\Policies\Microsoft\Windows\System", "UploadUserActivities", 0),
    (HKLM, r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location", "Value", "Deny"),
    (HKLM, r"SOFTWARE\Microsoft\MdmCommon\SettingValues", "LocationSyncEnabled", 0),
    (HKLM, r"SOFTWARE\Microsoft\Windows\Windows Error Reporting", "Disabled", 1),
]
# Telemetry, WAP push (feeds telemetry) and error reporting. The old PC no
# longer had the first two at all.
TELEMETRY_SERVICES = ["DiagTrack", "dmwappushservice", "WerSvc"]


def copy(src, dst, backup=False):
    if not os.path.exists(src):
        return
    if os.path.isdir(src):
        for root, dirs, files in os.walk(src):
            # hooks/data and scripts/data are runtime logs (read-guard counters, ollama usage).
            # Skill .venv/node_modules hold absolute paths and break when moved; reinstall them.
            dirs[:] = [d for d in dirs if d not in SKIP_DIRS]
            for f in files:
                rel = os.path.relpath(os.path.join(root, f), src)
                copy(os.path.join(root, f), os.path.join(dst, rel), backup)
        return
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    if backup and os.path.exists(dst):
        shutil.copy2(dst, dst + ".pre-restore")
        if os.path.basename(dst) == "MEMORY.md":
            # Both PCs may have added memories since: keep this PC's index, append the rest.
            with open(dst, encoding="utf-8") as f:
                mine = f.read().splitlines()
            with open(src, encoding="utf-8") as f:
                theirs = [l for l in f.read().splitlines() if l.strip() and l not in mine]
            with open(dst, "w", encoding="utf-8") as f:
                f.write("\n".join(mine + theirs) + "\n")
            return
    shutil.copy2(src, dst)


def project_key(path):
    """Claude's folder name for a project: its path with every non-alphanumeric char as '-'."""
    return re.sub(r"[^A-Za-z0-9]", "-", path.rstrip("/\\"))


def map_key(key, maps):
    # Keys are lossy (C:/a_b and C:/a/b both give C--a-b), so match on the encoded prefix
    # up to a '-' boundary. Case-insensitive: drive letters come as c: or C:, and NTFS folds case.
    for old, new in maps:
        o = project_key(old)
        if key.lower() == o.lower() or key.lower().startswith(o.lower() + "-"):
            return project_key(new) + key[len(o):]
    return key


def project_cwd(folder):
    """The repo path a project folder belongs to, from the first transcript line that names it."""
    for name in sorted(os.listdir(folder)):
        if name.endswith(".jsonl"):
            with open(os.path.join(folder, name), encoding="utf-8", errors="replace") as f:
                for line in f:
                    m = re.search(r'"cwd":("(?:[^"\\]|\\.)*")', line)
                    if m:
                        return json.loads(m.group(1))
    return None


def export(out, history):
    for item in CLAUDE_ITEMS:
        copy(os.path.join(CLAUDE, item), os.path.join(out, "claude", item))
    projects = os.path.join(CLAUDE, "projects")
    paths = {}
    for p in os.listdir(projects):
        src = os.path.join(projects, p)
        if history:
            shutil.copytree(src, os.path.join(out, "claude", "projects", p), dirs_exist_ok=True)
        else:
            copy(os.path.join(src, "memory"), os.path.join(out, "claude", "projects", p, "memory"))
        if os.path.isdir(os.path.join(src, "memory")):
            paths[p] = project_cwd(src)
    for item in VSCODE_ITEMS:
        copy(os.path.join(VSCODE, item), os.path.join(out, "vscode", item))
    for item in OTHER_FILES:
        copy(os.path.join(HOME, item), os.path.join(out, "home", item))
    # Read the extension list from disk: `code --list-extensions` fails when
    # run from inside VS Code's own terminal environment.
    with open(os.path.join(HOME, ".vscode", "extensions", "extensions.json"), encoding="utf-8") as f:
        exts = sorted({e["identifier"]["id"] for e in json.load(f)})
    with open(os.path.join(out, "vscode-extensions.txt"), "w", encoding="utf-8") as f:
        f.write("\n".join(exts) + "\n")
    with open(os.path.join(out, "manifest.json"), "w", encoding="utf-8") as f:
        json.dump({"home": HOME, "history": history, "projects": paths}, f, indent=2)
    npm = shutil.which("npm")
    if npm:
        deps = json.loads(subprocess.run([npm, "ls", "-g", "--depth=0", "--json"],
                                         capture_output=True, text=True).stdout).get("dependencies", {})
        with open(os.path.join(out, "npm-globals.txt"), "w", encoding="utf-8") as f:
            f.write("".join(name + "\n" for name in sorted(deps)))
    # Top-level copies so the new PC can run E:/setup/VSCode_init.cmd.
    shutil.copy2(os.path.abspath(__file__), out)
    with open(os.path.join(out, "VSCode_init.cmd"), "w", encoding="utf-8", newline="\r\n") as f:
        f.write(BOOTSTRAP_CMD)
    # One file to carry; the zip holds the folder itself, so "Extract All" recreates it.
    archive = shutil.make_archive(out, "zip", os.path.dirname(out), os.path.basename(out))
    # Git object files are read-only; clear the flag and retry.
    shutil.rmtree(out, onexc=lambda func, path, _: (os.chmod(path, 0o666), func(path)))
    print(f"Exported to {archive}")
    print("New PC: Extract All, then run VSCode_init.cmd inside as administrator.")


def restore(src, maps):
    with open(os.path.join(src, "manifest.json"), encoding="utf-8") as f:
        manifest = json.load(f)
    old_home = manifest["home"]
    install_tools()
    for item in os.listdir(os.path.join(src, "claude")):
        if item != "projects":
            copy(os.path.join(src, "claude", item), os.path.join(CLAUDE, item), backup=True)
    projects = os.path.join(src, "claude", "projects")
    paths = manifest.get("projects", {})  # exports before 2026-12-04 have none
    missing = []
    for key in os.listdir(projects) if os.path.isdir(projects) else []:
        new_key = map_key(key, maps)
        if new_key != key:
            print(f"Moved project {key} -> {new_key}")
        elif paths.get(key) and not os.path.isdir(paths[key]):
            missing.append(paths[key])
        copy(os.path.join(projects, key), os.path.join(CLAUDE, "projects", new_key), backup=True)
    if missing:
        print("Memory kept under paths not on this PC, so it won't load:\n  " + "\n  ".join(missing))
        print("If those repos live elsewhere here, rerun with --map=OLD=NEW, e.g. --map=D:/Workspace=C:/_Workspace")
    copy(os.path.join(src, "vscode"), VSCODE, backup=True)
    copy(os.path.join(src, "home"), HOME, backup=True)

    if os.path.normcase(old_home) != os.path.normcase(HOME):
        settings = os.path.join(CLAUDE, "settings.json")
        with open(settings, encoding="utf-8") as f:
            text = f.read()
        # Hooks use forward slashes; additionalDirectories use JSON-escaped backslashes.
        for old, new in [(old_home.replace("\\", "/"), HOME.replace("\\", "/")),
                         (old_home.replace("\\", "\\\\"), HOME.replace("\\", "\\\\"))]:
            text = text.replace(old, new)
        with open(settings, "w", encoding="utf-8") as f:
            f.write(text)
        print(f"Rewrote {old_home} -> {HOME} in settings.json")

    exts = os.path.join(src, "vscode-extensions.txt")
    code = shutil.which("code")
    if os.path.exists(exts) and code:
        for ext in open(exts, encoding="utf-8").read().split():
            subprocess.run([code, "--install-extension", ext], capture_output=True)
    elif os.path.exists(exts):
        print("VS Code CLI not found; install extensions from vscode-extensions.txt by hand.")
    globals_txt = os.path.join(src, "npm-globals.txt")
    npm = shutil.which("npm")
    if os.path.exists(globals_txt) and npm:
        for pkg in open(globals_txt, encoding="utf-8").read().split():
            subprocess.run([npm, "install", "-g", pkg], capture_output=True)
    elif os.path.exists(globals_txt):
        print("npm not found; install the packages in npm-globals.txt by hand.")

    privacy()
    print("Restored. Next: claude login, ssh keys, gh auth login, tailscale login.")
    print("Install by hand (vendor downloads): " + ", ".join(MANUAL_INSTALLS) + ".")
    print("Don't sign in to VS Code Settings Sync.")


def refresh_path():
    """Pick up PATH entries the installers just added, without a new shell."""
    parts = []
    for hive, key in [(HKLM, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment"),
                      (HKCU, "Environment")]:
        try:
            with winreg.OpenKey(hive, key) as k:
                parts.append(os.path.expandvars(winreg.QueryValueEx(k, "Path")[0]))
        except OSError:
            pass
    os.environ["PATH"] = ";".join(parts + [os.environ["PATH"]])


def install_tools():
    winget = shutil.which("winget")
    if not winget:
        sys.exit("winget not found. Update 'App Installer' from the Microsoft Store, then rerun.")
    for pkg, extra in WINGET_PACKAGES:
        print(f"Installing {pkg} ...", flush=True)
        # Already-installed packages get upgraded instead, or skipped when current.
        r = subprocess.run([winget, "install", "-e", "--id", pkg, "--silent",
                            "--accept-package-agreements", "--accept-source-agreements",
                            "--disable-interactivity"] + extra, capture_output=True, text=True)
        if r.returncode != 0 and "already installed" not in r.stdout.lower():
            print(f"  {pkg} failed (exit {r.returncode}); install it by hand.")
    refresh_path()


def privacy():
    for name, value in TELEMETRY_ENV.items():
        subprocess.run(["setx", name, value], capture_output=True)
    admin = bool(ctypes.windll.shell32.IsUserAnAdmin())
    skipped = 0
    for hive, path, name, value in WINDOWS_PRIVACY:
        if hive == HKLM and not admin:
            skipped += 1
            continue
        with winreg.CreateKeyEx(hive, path, 0, winreg.KEY_SET_VALUE) as key:
            kind = winreg.REG_SZ if isinstance(value, str) else winreg.REG_DWORD
            winreg.SetValueEx(key, name, 0, kind, value)
    if admin:
        for svc in TELEMETRY_SERVICES:
            # A service missing from this Windows build just fails quietly.
            subprocess.run(["sc", "stop", svc], capture_output=True)
            subprocess.run(["sc", "config", svc, "start=", "disabled"], capture_output=True)
    else:
        print(f"Not elevated: skipped {skipped} machine-wide values and the services. "
              "Rerun `privacy` as administrator.")
    pio = os.path.join(HOME, ".platformio", "penv", "Scripts", "pio.exe")
    if os.path.exists(pio):
        subprocess.run([pio, "settings", "set", "enable_telemetry", "No"], capture_output=True)
    else:
        print("PlatformIO not installed yet; rerun `privacy` after installing it.")
    print("Privacy applied. Sign out once for the Start search change.")
    print("Account toggles stay with the account: claude.ai data privacy, ChatGPT data")
    print("controls + Codex 'Include environments', Antigravity 'Enable Telemetry'.")


def pick_folder(title):
    from tkinter import Tk, filedialog
    root = Tk()
    root.withdraw()
    root.attributes("-topmost", True)  # else the dialog can open behind the console
    path = filedialog.askdirectory(title=title, parent=root)
    root.destroy()
    if not path:
        sys.exit("No folder chosen, nothing done.")
    return path


def ask_yes_no(title, question):
    from tkinter import Tk, messagebox
    root = Tk()
    root.withdraw()
    root.attributes("-topmost", True)
    answer = messagebox.askyesno(title, question, parent=root)
    root.destroy()
    return answer


args = [a for a in sys.argv[1:] if not a.startswith("--")]
cmd = args[0] if args else "export"
if cmd == "privacy":
    privacy()
elif cmd == "restore":
    if len(args) > 1:
        src = args[1]
    else:
        # Default: the export folder this copy of the script sits in.
        src = os.path.dirname(os.path.abspath(__file__))
        if not os.path.exists(os.path.join(src, "manifest.json")):
            src = pick_folder("Choose the export folder (VSCode_setup)")
    maps = [a[len("--map="):].split("=", 1) for a in sys.argv[1:] if a.startswith("--map=")]
    if any(len(m) != 2 for m in maps):
        sys.exit("--map needs OLD=NEW, e.g. --map=D:/Workspace=C:/_Workspace")
    restore(os.path.abspath(src), maps)
elif cmd == "export":
    if len(args) > 1:
        out, history = args[1], "--with-history" in sys.argv
    else:
        out = os.path.join(pick_folder("Choose where to save the export"), "VSCode_setup")
        history = "--with-history" in sys.argv or ask_yes_no(
            "VSCode_init", "Include Claude chat history (for /resume)?\n\nNo = memory only, much smaller.")
    export(os.path.abspath(out), history)
else:
    sys.exit(__doc__)
