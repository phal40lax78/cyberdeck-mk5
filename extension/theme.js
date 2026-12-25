// What VS Code's colour theme is, for the overlay's "VS Code" theme. No API
// gives an extension the theme's name or colours (window.activeColorTheme has
// only its kind), so the name comes from the settings and the colours from
// the theme's own JSON file. vscode is handed in where it is needed, never
// required here.
const fs = require('fs');
const path = require('path');

// every setting body() reads or a change of which changes what it says
const SETTINGS = ['workbench.colorTheme', 'workbench.preferredDarkColorTheme', 'workbench.preferredLightColorTheme',
    'workbench.preferredHighContrastColorTheme', 'workbench.preferredHighContrastLightColorTheme',
    'workbench.colorCustomizations', 'window.autoDetectColorScheme'];

const KINDS = ['dark', 'light', 'hc-dark', 'hc-light'];
// a theme contribution's uiTheme; one without is vs-dark, as VS Code takes it
const UI_KINDS = { vs: 'light', 'vs-dark': 'dark', 'hc-black': 'hc-dark', 'hc-light': 'hc-light' };
const PREFERRED = { dark: 'preferredDark', light: 'preferredLight', 'hc-dark': 'preferredHC', 'hc-light': 'preferredHCLight' };

// VS Code's own colour where a theme omits one, in the order of KINDS, read
// from an installed VS Code; null where it has none
const DEFAULTS = {
    'editor.background': ['#1E1E1E', '#FFFFFF', '#000000', '#FFFFFF'],
    'editor.foreground': ['#BBBBBB', '#333333', '#FFFFFF', '#292929'],
    'editorWidget.background': ['#252526', '#F3F3F3', '#0C141F', '#FFFFFF'],
    'contrastBorder': [null, null, '#6FC3DF', '#0F4A85'],
    // high contrast's is its contrastBorder, which comes first anyway
    'panel.border': ['#80808059', '#80808059', null, null],
    'focusBorder': ['#007FD4', '#0090F1', '#F38518', '#006BBD'],
    'list.hoverBackground': ['#2A2D2E', '#F0F0F0', '#FFFFFF1A', '#0F4A851A'],
    'input.background': ['#3C3C3C', '#FFFFFF', '#000000', '#FFFFFF']
};

// JSON with comments and trailing commas. A string is matched whole first, so
// what looks like a comment or a comma inside one stays.
function parseJsonc(text) {
    const bare = String(text).replace(/^\uFEFF/, '')
        .replace(/("(?:\\.|[^"\\])*")|\/\/[^\r\n]*|\/\*[\s\S]*?\*\//g, (m, str) => str || ' ');
    return JSON.parse(bare.replace(/("(?:\\.|[^"\\])*")|,(\s*[\]}])/g, (m, str, close) => str || close));
}

// vscode.ColorThemeKind's numbers
function kindOf(n) { return { 1: 'light', 2: 'dark', 3: 'hc-dark', 4: 'hc-light' }[n] || 'dark'; }

// The theme of that name among themes: by id, else by label. An id from before
// "Default " was dropped still names it.
function named(name, themes) {
    if (typeof name !== 'string' || !name) return null;
    const find = (n) => themes.find(t => t.id === n) || themes.find(t => t.label === n);
    return find(name) || (name.startsWith('Default ') && find(name.slice('Default '.length))) || null;
}
function ofKind(kind, themes) { return themes.filter(t => UI_KINDS[t.uiTheme || 'vs-dark'] === kind); }

// The contributed theme the settings name, of the active kind; else null.
// With autoDetect on, the preferred theme of the kind is what is drawn; off,
// colorTheme is, save that autoDetectHighContrast switches to the preferred
// one by itself.
function pickTheme(kind, conf, themes) {
    const preferred = conf[PREFERRED[kind]];
    const own = ofKind(kind, themes);
    return conf.autoDetect ? named(preferred, own) || named(conf.colorTheme, own) : named(conf.colorTheme, own) || named(preferred, own);
}

// Whether what is drawn is only looked at in VS Code's theme list: dark or
// light, while the settings still name a theme of another kind. No API names
// the one looked at. High contrast, or anything with autoDetect on, can be
// the OS's switch as well, so it is not taken for a look.
function previewing(kind, conf, themes) {
    if (conf.autoDetect || kind.startsWith('hc-')) return false;
    return !named(conf.colorTheme, ofKind(kind, themes)) && !!named(conf.colorTheme, themes);
}

function isMap(v) { return !!v && typeof v === 'object' && !Array.isArray(v); }
// one colour over what is there; the word "default" takes it out
function setColour(colors, key, value) {
    if (value === 'default') delete colors[key];
    else if (typeof value === 'string') colors[key] = value;
}

// The colours of a theme file and the files it includes, the including file
// winning; null where they cannot be read. readFile(path) gives a file's text.
function readTheme(file, readFile) {
    const chain = [], seen = new Set();
    try {
        for (let f = file; f && chain.length <= 10 && !seen.has(path.resolve(f));) {
            if (!/\.json$/i.test(f)) return null;
            seen.add(path.resolve(f));
            const t = parseJsonc(readFile(f));
            chain.push(t);
            f = typeof t.include === 'string' ? path.join(path.dirname(f), t.include) : null;
        }
    } catch (e) { return null; }
    let colors = null;
    for (const t of chain.reverse()) {
        if (!isMap(t.colors)) continue;
        colors = colors || {};
        for (const [k, v] of Object.entries(t.colors)) setColour(colors, k, v);
    }
    return colors;
}

// "Abyss" or "Solarized*": a * at either end is a wildcard
function nameMatches(pattern, name) {
    const head = pattern.startsWith('*'), tail = pattern.length > 1 && pattern.endsWith('*');
    const s = pattern.slice(head ? 1 : 0, tail ? -1 : pattern.length);
    if (head && tail) return name.includes(s);
    return head ? name.endsWith(s) : tail ? name.startsWith(s) : name === s;
}

// workbench.colorCustomizations over a theme's colours: its plain entries,
// then the [Name] blocks that name this theme ([A][B] names two)
function customise(colors, custom, name) {
    const out = Object.assign({}, colors);
    const entries = isMap(custom) ? Object.entries(custom) : [];
    for (const [k, v] of entries) if (!k.startsWith('[')) setColour(out, k, v);
    for (const [k, v] of entries) {
        if (!k.startsWith('[') || !isMap(v)) continue;
        if (!(k.match(/\[.+?\]/g) || []).some(s => nameMatches(s.slice(1, -1), name))) continue;
        for (const [key, value] of Object.entries(v)) setColour(out, key, value);
    }
    return out;
}

// The file's colors: what the overlay builds its colours from, VS Code's own
// default where the theme omits one
function resolve(kind, name, colors) {
    const at = KINDS.indexOf(kind);
    const of = (key) => colors[key] || (DEFAULTS[key] && DEFAULTS[key][at]) || undefined;
    // one with no alpha draws nothing, so it must not stand in for the border
    const set = of('contrastBorder');
    const contrast = set && !/^#(.{3}0|.{6}00)$/.test(set) ? set : undefined;
    return {
        background: of('editor.background'),
        foreground: colors['editor.foreground'] || colors['foreground'] || of('editor.foreground'),
        surface: of('editorWidget.background'),
        ...(contrast ? { contrastBorder: contrast } : {}),
        border: contrast || colors['widget.border'] || of('panel.border'),
        accent: of('focusBorder'),
        hover: of('list.hoverBackground'),
        input: of('input.background')
    };
}

// data/vscode-theme.json's object, from the live vscode module. colors is
// left out where the theme was not found or could not be read: the overlay
// then draws its own dark or light by kind. Null while a theme is previewed:
// the pick, or leaving the list, is what tells.
function body(vscode) {
    const kind = kindOf(vscode.window.activeColorTheme.kind);
    const workbench = vscode.workspace.getConfiguration('workbench');
    const conf = {
        colorTheme: workbench.get('colorTheme'),
        preferredDark: workbench.get('preferredDarkColorTheme'),
        preferredLight: workbench.get('preferredLightColorTheme'),
        preferredHC: workbench.get('preferredHighContrastColorTheme'),
        preferredHCLight: workbench.get('preferredHighContrastLightColorTheme'),
        autoDetect: vscode.workspace.getConfiguration('window').get('autoDetectColorScheme')
    };
    const themes = [];
    for (const e of vscode.extensions.all || []) {
        const list = e.packageJSON && e.packageJSON.contributes && e.packageJSON.contributes.themes;
        for (const t of Array.isArray(list) ? list : []) {
            if (t && typeof t.path === 'string') themes.push({ id: t.id || t.label, label: t.label, uiTheme: t.uiTheme, file: path.join(e.extensionPath, t.path) });
        }
    }
    if (previewing(kind, conf, themes)) return null;
    const theme = pickTheme(kind, conf, themes);
    const name = String((theme ? theme.id : conf.colorTheme) || '');
    const out = { v: 1, kind, name };
    const colors = theme && readTheme(theme.file, f => fs.readFileSync(f, 'utf8'));
    if (colors) out.colors = resolve(kind, name, customise(colors, workbench.get('colorCustomizations'), name));
    return out;
}

module.exports = { SETTINGS, parseJsonc, kindOf, pickTheme, previewing, readTheme, customise, resolve, body };
