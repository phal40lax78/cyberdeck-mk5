# tests/vectors/worktree.ps1: native/vectors/worktree.json.
# A job in a worktree of its
# own (src/queue.ps1's "a job in its own worktree"): the slug, the base a
# worktree would start from, Initialize-ChatqWorktree, Reset-ChatqLostWorktree,
# Get-ChatqWorktreeStatus, Format-ChatqWorktreeWork and the registry's
# Set-ChatqWorktreeEntry. Read by native/crates/chatq-core/tests/
# worktree_vectors.rs, which gives chatq_core::worktree the same inputs.
#
# Git is real: every case builds a repository under the case's folder D from
# input.setup, a list of steps (the runner builds the same, and a vector needs
# git on PATH: Register-NvVector -Needs). A step:
#   init    {dir, branch}   git init in D\dir, the repository's own settings
#                           (no autocrlf, a name and email) so no PC's config
#                           reaches it
#   write   {file, text}    D\file, UTF-8 without a BOM, LF
#   commit  {dir, name}     add everything, commit at a fixed date; `name`
#                           stands for the commit's sha in every answer
#   git     {dir, args}     git -C D\dir args, its result not looked at
#   mkdir   {dir}  rm {dir}  a folder made, or deleted with what is in it
#   junction {dir, target}  D\dir a junction to the folder D\target
# "<D>" in any text of the input is D, and in an answer the other way round:
# a sha is its commit's name in angle brackets (a 7 digit one too, `<c1:7>`).
#
# input.kind:
#   slug     ConvertTo-ChatqBranchSlug of input.title -> {value}
#   base     Get-ChatqWorktreeBase of input.folder (input.dirty: -WithDirty)
#            -> {error, top, main, sub, home, head, headName, dirty}
#   init     Initialize-ChatqWorktree of input.job -> {result, job (after), calls,
#            registry, branches, worktrees, home}: Save-ChatqJob, Write-
#            ChatqJobLog and Get-ChatqStamp are stood in for (the stamp is
#            input.stamp), and the calls are recorded; the registry is data/
#            worktrees.json read back (input.registry: its text before, input.hold
#            holds data/worktrees.lock open so the write waits its 3 s out); the
#            rest is the repository input.repo after: its branches, `git worktree
#            list` and the names in input.homeDir.
#   reset    Reset-ChatqLostWorktree of input.job -> {value, job, calls, registry,
#            branches, worktrees}
#   status   Get-ChatqWorktreeStatus of input.entry -> the table's fields
#   work     Format-ChatqWorktreeWork of input.status -> {value}
#   entry    Set-ChatqWorktreeEntry input.path input.entry (null drops it) over
#            input.registry -> {registry (null: no file)}
#
# The world: an empty data/ of the case's own, and the claude home D\claude
# where a job names none (the one thing a PC would otherwise give).

$script:NvWtStamp = '2026-12-07T01:02:03.4567890Z'
$script:NvWtDate = '2026-01-02T03:04:05+00:00'

function Expand-NvWtText([string]$Text, $Ctx, [switch]$Json) {
    # "<D>" the case's folder (-Json: as a JSON string holds it) and "<name>" a
    # named commit's sha
    $d = if ($Json) { ([string]$Ctx.D).Replace('\', '\\') } else { [string]$Ctx.D }
    $t = $Text.Replace('<D>', $d)
    foreach ($n in @($Ctx.Shas.Keys)) { $t = $t.Replace("<$n>", [string]$Ctx.Shas[$n]) }
    return $t
}

function Expand-NvWt($V, $Ctx) {
    # an input value as the case runs it
    if ($null -eq $V) { return $null }
    if ($V -is [string]) { return Expand-NvWtText $V $Ctx }
    if ($V -is [System.Management.Automation.PSCustomObject]) {
        $o = [ordered]@{}
        foreach ($p in $V.PSObject.Properties) { $o[$p.Name] = Expand-NvWt $p.Value $Ctx }
        return $o
    }
    if ($V -is [array]) { return , @($V | ForEach-Object { Expand-NvWt $_ $Ctx }) }
    return $V
}

function ConvertTo-NvWtObject($V) {
    # an expanded value as ConvertFrom-Json holds it: objects, not tables
    if ($V -is [System.Collections.IDictionary]) {
        $o = [ordered]@{}
        foreach ($k in $V.Keys) { $o[$k] = ConvertTo-NvWtObject $V[$k] }
        return [pscustomobject]$o
    }
    if ($V -is [array]) { return , @($V | ForEach-Object { ConvertTo-NvWtObject $_ }) }
    return $V
}

function ConvertTo-NvWtPlain($V) {
    if ($null -eq $V) { return $null }
    if ($V -is [System.Management.Automation.PSCustomObject] -or $V -is [System.Collections.IDictionary]) {
        $o = [ordered]@{}
        $names = if ($V -is [System.Collections.IDictionary]) { @($V.Keys) } else { @($V.PSObject.Properties.Name) }
        foreach ($n in $names) {
            # not $(if ...): a subexpression unrolls a list, an empty one to nothing
            if ($V -is [System.Collections.IDictionary]) { $item = $V[$n] } else { $item = $V.$n }
            $o[[string]$n] = ConvertTo-NvWtPlain $item
        }
        return $o
    }
    if ($V -is [array]) { return , @($V | ForEach-Object { ConvertTo-NvWtPlain $_ }) }
    return $V
}

function Hide-NvWtText([string]$Text, [string]$D, $Shas) {
    # the case's folder, in either slash or as a chat's folder name, and every sha, out of a text
    $t = $Text
    foreach ($n in @($Shas.Keys)) {
        $s = [string]$Shas[$n]
        $t = $t.Replace($s, "<$n>").Replace($s.Substring(0, 7), "<${n}:7>")
    }
    $t = [regex]::Replace($t, [regex]::Escape($D), '<D>', 'IgnoreCase')
    $t = [regex]::Replace($t, [regex]::Escape($D.Replace('\', '/')), '<D>', 'IgnoreCase')
    # and as a chat's folder name spells it (every other character a dash)
    return [regex]::Replace($t, [regex]::Escape(($D -replace '[^A-Za-z0-9]', '-')), '<Dslug>', 'IgnoreCase')
}

function ConvertTo-NvWtNorm($V, [string]$D, $Shas) {
    # an answer as the vector holds it: plain data, texts and keys hidden
    if ($null -eq $V) { return $null }
    if ($V -is [string]) { return Hide-NvWtText $V $D $Shas }
    if ($V -is [System.Management.Automation.PSCustomObject] -or $V -is [System.Collections.IDictionary]) {
        $o = [ordered]@{}
        $names = if ($V -is [System.Collections.IDictionary]) { @($V.Keys) } else { @($V.PSObject.Properties.Name) }
        foreach ($n in $names) {
            if ($V -is [System.Collections.IDictionary]) { $item = $V[$n] } else { $item = $V.$n }
            $o[(Hide-NvWtText ([string]$n) $D $Shas)] = ConvertTo-NvWtNorm $item $D $Shas
        }
        return $o
    }
    if ($V -is [array]) { return , @($V | ForEach-Object { ConvertTo-NvWtNorm $_ $D $Shas }) }
    if ($V -is [bool] -or $V -is [int] -or $V -is [long] -or $V -is [double]) { return $V }
    return [string]$V
}

function Invoke-NvWtSetup($Ops, [string]$D) {
    # the repositories a case needs, made; the shas of its named commits
    $shas = [ordered]@{}
    $cfg = @('-c', 'core.autocrlf=false')
    foreach ($op in @($Ops)) {
        $dir = if ($op.dir) { Join-Path $D ([string]$op.dir) } else { $D }
        switch ([string]$op.op) {
            'init' {
                $null = New-Item -ItemType Directory -Path $dir -Force
                # a failed init stops here: the sandbox sits inside the tool's own
                # repository, where every later git step would find that one
                $i = Invoke-ChatqGit $dir @('init', '-q', '-b', [string]$op.branch)
                if ($i.Code -ne 0) { throw "git init: $($i.Err)" }
                foreach ($kv in @(@('core.autocrlf', 'false'), @('commit.gpgsign', 'false'), @('user.name', 'vector'), @('user.email', 'vector@example.com'))) {
                    $null = Invoke-ChatqGit $dir @('config', $kv[0], $kv[1])
                }
            }
            'write' {
                $f = Join-Path $D ([string]$op.file)
                $null = New-Item -ItemType Directory -Path (Split-Path -Parent $f) -Force
                [IO.File]::WriteAllText($f, ([string]$op.text).Replace("`r`n", "`n"), $script:NvUtf8)
            }
            'commit' {
                $save = @{}
                foreach ($k in 'GIT_AUTHOR_DATE', 'GIT_COMMITTER_DATE') { $save[$k] = [Environment]::GetEnvironmentVariable($k, 'Process'); [Environment]::SetEnvironmentVariable($k, $script:NvWtDate, 'Process') }
                try {
                    $null = Invoke-ChatqGit $dir (@($cfg) + @('add', '-A'))
                    $c = Invoke-ChatqGit $dir (@($cfg) + @('commit', '-q', '--allow-empty', '-m', [string]$op.name))
                    if ($c.Code -ne 0) { throw "git commit: $($c.Err)" }
                }
                finally { foreach ($k in $save.Keys) { [Environment]::SetEnvironmentVariable($k, $save[$k], 'Process') } }
                $shas[[string]$op.name] = (Invoke-ChatqGit $dir @('rev-parse', 'HEAD')).Out.Trim()
            }
            'git' { $null = Invoke-ChatqGit $dir (@($op.args | ForEach-Object { ([string]$_).Replace('<D>', $D) })) }
            'mkdir' { $null = New-Item -ItemType Directory -Path $dir -Force }
            'rm' { Remove-Item -LiteralPath $dir -Recurse -Force }
            'junction' { $null = New-Item -ItemType Junction -Path $dir -Target (Join-Path $D ([string]$op.target)) }
            default { throw "worktree vector: no setup step '$($op.op)'" }
        }
    }
    return $shas
}

function Sort-NvWt($List) {
    # texts in code unit order, which is how the Rust side sorts
    $a = [string[]]@(@($List) | Where-Object { $null -ne $_ })
    [Array]::Sort($a, [StringComparer]::Ordinal)
    return , $a
}

function Get-NvWtRepoView($In, [string]$D) {
    # the repository after: its branches, its worktrees and the folders in a home
    $wtV = [ordered]@{}
    $repo = Join-Path $D ([string]$In.repo)
    $b = Invoke-ChatqGit $repo @('for-each-ref', '--format=%(refname:short)', 'refs/heads')
    $wtV.branches = Sort-NvWt ([string]$b.Out -split "\r?\n" | Where-Object { $_ })
    $w = Invoke-ChatqGit $repo @('worktree', 'list', '--porcelain')
    $wtV.worktrees = @(([string]$w.Out -split "\r?\n" | Where-Object { $_ -like 'worktree *' } | ForEach-Object { $_.Substring(9) }))
    return $wtV
}

function Get-NvWtHome($In, [string]$D) {
    if (-not $In.homeDir) { return , @() }
    $p = Join-Path $D ([string]$In.homeDir)
    if (-not (Test-Path -LiteralPath $p -PathType Container)) { return $null }
    $names = Sort-NvWt @(Get-ChildItem -LiteralPath $p -Name)
    return , $names
}

function Read-NvWtRegistry {
    if (-not (Test-Path -LiteralPath $script:ChatqWorktreesPath)) { return $null }
    return ConvertTo-NvWtPlain (Read-NvJson ([IO.File]::ReadAllText($script:ChatqWorktreesPath, $script:NvUtf8)))
}

function Enter-NvWt($In, [string]$Case) {
    # the case's folder with its setup made, its data/ and registry; D, shas
    $D = Enter-NvData $Case
    # git looks no higher than the case's folder: the sandbox sits inside the
    # tool's own repository, which would answer for a folder that is no worktree
    $env:GIT_CEILING_DIRECTORIES = $D
    $wtCtx = @{ D = $D; Shas = (Invoke-NvWtSetup $In.setup $D) }
    if ($null -ne $In.registry) { [IO.File]::WriteAllText($script:ChatqWorktreesPath, (Expand-NvWtText ([string]$In.registry) $wtCtx -Json), $script:NvUtf8) }
    return $wtCtx
}

function Invoke-NvWtInit($In, [string]$Case) {
    $wtCalls = [System.Collections.Generic.List[object]]::new()
    $wt = Enter-NvWt $In $Case
    $D = $wt.D
    function Save-ChatqJob { param($Job, [switch]$Existing) $wtCalls.Add([ordered]@{ call = 'Save-ChatqJob'; existing = [bool]$Existing }); return $true }
    function Write-ChatqJobLog { param([string]$Text) $wtCalls.Add([ordered]@{ call = 'Write-ChatqJobLog'; text = $Text }) }
    function Get-ChatqStamp { return [string]$In.stamp }
    $wtJob = ConvertTo-NvWtObject (Expand-NvWt $In.job $wt)
    $wtHold = $null
    if ($In.hold) { $wtHold = [System.IO.File]::Open((Join-Path $script:ChatqData 'worktrees.lock'), 'OpenOrCreate', 'ReadWrite', 'None') }
    $wtHome = $script:ChatClaudeHome
    $script:ChatClaudeHome = Join-Path $D 'claude'
    try { $wtGot = Initialize-ChatqWorktree $wtJob }
    finally { $script:ChatClaudeHome = $wtHome; if ($wtHold) { $wtHold.Dispose() } }
    $wtA = [ordered]@{
        result = [ordered]@{ error = $wtGot.Error; made = [bool]$wtGot.Made; reused = [bool]$wtGot.Reused; branch = $wtGot.Branch; path = $wtGot.Path }
        job = ConvertTo-NvWtPlain $wtJob
        calls = @($wtCalls)
        registry = Read-NvWtRegistry
    }
    $wtView = Get-NvWtRepoView $In $D
    $wtA.branches = $wtView.branches
    $wtA.worktrees = $wtView.worktrees
    $wtA.home = Get-NvWtHome $In $D
    # a junction goes first: Windows PowerShell's Remove-Item -Recurse walks into one
    foreach ($op in @($In.setup)) { if ($op.op -eq 'junction') { [IO.Directory]::Delete((Join-Path $D ([string]$op.dir)), $false) } }
    return ConvertTo-NvWtNorm $wtA $D $wt.Shas
}

function Invoke-NvWtReset($In, [string]$Case) {
    $wtCalls = [System.Collections.Generic.List[object]]::new()
    $wt = Enter-NvWt $In $Case
    $D = $wt.D
    function Save-ChatqJob { param($Job, [switch]$Existing) $wtCalls.Add([ordered]@{ call = 'Save-ChatqJob'; existing = [bool]$Existing }); return $true }
    $wtJob = ConvertTo-NvWtObject (Expand-NvWt $In.job $wt)
    $wtHome = $script:ChatClaudeHome
    $script:ChatClaudeHome = Join-Path $D 'claude'
    try { $wtGot = Reset-ChatqLostWorktree $wtJob }
    finally { $script:ChatClaudeHome = $wtHome }
    $wtA = [ordered]@{ value = [bool]$wtGot; job = ConvertTo-NvWtPlain $wtJob; calls = @($wtCalls); registry = Read-NvWtRegistry }
    $wtView = Get-NvWtRepoView $In $D
    $wtA.branches = $wtView.branches
    $wtA.worktrees = $wtView.worktrees
    return ConvertTo-NvWtNorm $wtA $D $wt.Shas
}

function Invoke-NvWtBase($In, [string]$Case) {
    $wt = Enter-NvWt $In $Case
    $D = $wt.D
    $wtFolder = Expand-NvWt $In.folder $wt
    $wtB = if ($In.dirty) { Get-ChatqWorktreeBase $wtFolder -WithDirty } else { Get-ChatqWorktreeBase $wtFolder }
    $wtA = [ordered]@{
        error = $wtB.Error; top = $wtB.Top; main = $wtB.Main; sub = $wtB.Sub; home = $wtB.Home
        head = $wtB.Head; headName = $wtB.HeadName; dirty = [int]$wtB.Dirty
    }
    return ConvertTo-NvWtNorm $wtA $D $wt.Shas
}

function Invoke-NvWtStatus($In, [string]$Case) {
    $wt = Enter-NvWt $In $Case
    $D = $wt.D
    $wtS = Get-ChatqWorktreeStatus (ConvertTo-NvWtObject (Expand-NvWt $In.entry $wt))
    $wtA = [ordered]@{
        exists = [bool]$wtS.Exists; changes = [int]$wtS.Changes; ignored = [int]$wtS.Ignored
        commits = [int]$wtS.Commits; tip = $wtS.Tip; error = $wtS.Error
    }
    return ConvertTo-NvWtNorm $wtA $D $wt.Shas
}

function Invoke-NvWtEntry($In, [string]$Case) {
    $wt = Enter-NvWt $In $Case
    $D = $wt.D
    $wtHold = $null
    if ($In.hold) { $wtHold = [System.IO.File]::Open((Join-Path $script:ChatqData 'worktrees.lock'), 'OpenOrCreate', 'ReadWrite', 'None') }
    try { Set-ChatqWorktreeEntry ([string](Expand-NvWt $In.path $wt)) (ConvertTo-NvWtObject (Expand-NvWt $In.entry $wt)) }
    finally { if ($wtHold) { $wtHold.Dispose() } }
    return ConvertTo-NvWtNorm ([ordered]@{ registry = Read-NvWtRegistry }) $D $wt.Shas
}

Register-NvVector -Name 'worktree' -Needs { [bool](Get-Command git -CommandType Application -EA SilentlyContinue) } -About 'A job in a worktree of its own (src/queue.ps1), over real git repositories built from input.setup (steps init, write, commit, git, mkdir, rm; "<D>" is the case''s folder, a sha is its commit''s name). input.kind: slug (ConvertTo-ChatqBranchSlug of title) -> {value}; base (Get-ChatqWorktreeBase of folder, dirty: -WithDirty) -> {error, top, main, sub, home, head, headName, dirty}; init (Initialize-ChatqWorktree of job, with Save-ChatqJob, Write-ChatqJobLog and Get-ChatqStamp stood in for and recorded) -> {result, job, calls, registry, branches, worktrees, home}; reset (Reset-ChatqLostWorktree of job) -> {value, job, calls, registry, branches, worktrees}; status (Get-ChatqWorktreeStatus of entry) -> {exists, changes, ignored, commits, tip, error}; work (Format-ChatqWorktreeWork of status) -> {value}; entry (Set-ChatqWorktreeEntry of path and entry, null drops it, over registry, hold keeps the lock) -> {registry}. Rust: worktree' -Cases {
    function New-NvWtCase([string]$Name, $In) { [ordered]@{ name = $Name; input = $In } }
    # --- a repository, as the cases build it ---------------------------------------
    $main = @(
        [ordered]@{ op = 'init'; dir = 'repo'; branch = 'main' }
        [ordered]@{ op = 'write'; file = 'repo\a.txt'; text = "one`n" }
        [ordered]@{ op = 'commit'; dir = 'repo'; name = 'c1' }
    )
    $sub = @(
        [ordered]@{ op = 'init'; dir = 'repo'; branch = 'trunk' }
        [ordered]@{ op = 'write'; file = 'repo\src\app\b.txt'; text = "two`n" }
        [ordered]@{ op = 'write'; file = 'repo\a.txt'; text = "one`n" }
        [ordered]@{ op = 'commit'; dir = 'repo'; name = 'c1' }
        [ordered]@{ op = 'write'; file = 'repo\untracked\x.txt'; text = "x`n" }
        [ordered]@{ op = 'mkdir'; dir = 'repo\empty' }
    )
    $two = @($main) + @(
        [ordered]@{ op = 'write'; file = 'repo\a.txt'; text = "two`n" }
        [ordered]@{ op = 'commit'; dir = 'repo'; name = 'c2' }
    )
    $detached = @($two) + @([ordered]@{ op = 'git'; dir = 'repo'; args = @('checkout', '-q', '--detach', 'HEAD~1') })
    $nocommit = @([ordered]@{ op = 'init'; dir = 'repo'; branch = 'main' })
    $linked = @($main) + @([ordered]@{ op = 'git'; dir = 'repo'; args = @('worktree', 'add', '-q', '-b', 'side', '<D>\other\side') })
    $plain = @([ordered]@{ op = 'mkdir'; dir = 'plain' })
    function New-NvWtJob($More, [string[]]$Drop = @()) {
        $j = [ordered]@{
            id = '20261207-120000-ab12'; seq = 7; kind = 'new'; provider = 'claude'; title = 'Fix the build'; sessionId = 's1'
            cwd = '<D>\repo'; path = '<D>\claude\projects\old\s1.jsonl'; group = 'old'
            worktree = [ordered]@{ from = '<D>\repo'; repo = '<D>\repo'; sub = '' }
        }
        if ($More) { foreach ($k in @($More.Keys | Sort-Object)) { $j[$k] = $More[$k] } }
        foreach ($k in $Drop) { $j.Remove($k) }
        return $j
    }
    function New-NvWtInit([string]$Name, $Setup, $Job, $More = $null) {
        $in = [ordered]@{ kind = 'init'; setup = $Setup; job = $Job; repo = 'repo'; homeDir = 'repo.chatq-worktrees'; stamp = $script:NvWtStamp; registry = $null; hold = $false }
        if ($More) { foreach ($k in @($More.Keys | Sort-Object)) { $in[$k] = $More[$k] } }
        New-NvWtCase $Name $in
    }
    function New-NvWtWt($From, $More = $null) {
        $w = [ordered]@{ from = $From; repo = $From; sub = '' }
        if ($More) { foreach ($k in @($More.Keys | Sort-Object)) { $w[$k] = $More[$k] } }
        return $w
    }
    # --- the slug ------------------------------------------------------------------
    $titles = [ordered]@{
        'plain words' = 'Fix the build'; 'capitals' = 'FIX The BUILD'; 'runs of punctuation' = 'a -- b ... c!!'
        'leading and trailing' = '  --Fix it--  '; 'digits' = 'Release 2.0.1'; 'empty' = ''; 'spaces only' = '   '
        'one letter' = 'x'; 'exactly 30' = ('a' * 30); 'past 30' = ('a' * 40); 'cut at a dash' = (('a' * 29) + '-bcdef'); 'cut after a dash' = (('a' * 28) + ' bcdef')
        'cut leaves dashes' = (('ab ' * 11) + 'cd'); 'letters with accents' = (U 'caf\u00e9 cr\u00e8me'); 'Hangul' = (U '\ud55c\uae00 \uc81c\ubaa9')
        'Hangul and ASCII' = (U '\ud55c\uae00 fix 2'); 'an emoji' = (U 'ship \ud83d\ude80 it'); 'the Kelvin sign' = (U 'K\u212Aelvin')
        'a dotted capital I' = (U '\u0130stanbul'); 'a sharp s' = (U 'Stra\u00dfe'); 'a capital A with a ring' = (U '\u00c5ngstr\u00f6m')
        'a fullwidth letter' = (U '\uff21\uff22\uff23'); 'a Turkish dotless i' = (U 'k\u0131z'); 'underscores' = 'a_b_c'; 'a path' = 'C:\work\proj'
        'a line break' = "one`ntwo"
    }
    foreach ($k in $titles.Keys) { New-NvWtCase "slug: $k" ([ordered]@{ kind = 'slug'; title = $titles[$k]; setup = @() }) }
    New-NvWtCase 'slug: no title at all' ([ordered]@{ kind = 'slug'; title = $null; setup = @() })
    # --- the base ------------------------------------------------------------------
    function New-NvWtBase([string]$Name, $Setup, [string]$Folder, [bool]$Dirty = $false) {
        New-NvWtCase "base: $Name" ([ordered]@{ kind = 'base'; setup = $Setup; folder = $Folder; dirty = $Dirty })
    }
    New-NvWtBase 'the top of a checkout' $main '<D>\repo'
    New-NvWtBase 'with a trailing slash' $main '<D>\repo\'
    New-NvWtBase 'a folder under it' $sub '<D>\repo\src\app'
    New-NvWtBase 'a folder under it, forward slashes' $sub '<D>/repo/src/app'
    New-NvWtBase 'a folder in HEAD, empty here' $sub '<D>\repo\src'
    New-NvWtBase 'a folder not in HEAD (untracked)' $sub '<D>\repo\untracked'
    New-NvWtBase 'a folder not in HEAD (empty)' $sub '<D>\repo\empty'
    New-NvWtBase 'a detached HEAD' $detached '<D>\repo'
    New-NvWtBase 'no commit yet' $nocommit '<D>\repo'
    New-NvWtBase 'not a repository' $plain '<D>\plain'
    New-NvWtBase 'a folder that is not there' $main '<D>\nowhere'
    New-NvWtBase 'a folder in a linked worktree' $linked '<D>\other\side'
    New-NvWtBase 'dirty: clean' $main '<D>\repo' $true
    New-NvWtBase 'dirty: not asked' (@($main) + @([ordered]@{ op = 'write'; file = 'repo\a.txt'; text = "changed`n" })) '<D>\repo'
    New-NvWtBase 'dirty: a change and two untracked' (@($main) + @([ordered]@{ op = 'write'; file = 'repo\a.txt'; text = "changed`n" }; [ordered]@{ op = 'write'; file = 'repo\n1.txt'; text = "1`n" }; [ordered]@{ op = 'write'; file = 'repo\n2.txt'; text = "2`n" })) '<D>\repo' $true
    New-NvWtBase 'dirty: a folder of untracked files counts as one' (@($main) + @([ordered]@{ op = 'write'; file = 'repo\d\1.txt'; text = "1`n" }; [ordered]@{ op = 'write'; file = 'repo\d\2.txt'; text = "2`n" })) '<D>\repo' $true
    New-NvWtBase 'dirty: a name with Hangul' (@($main) + @([ordered]@{ op = 'write'; file = (U 'repo\\\ud55c.txt'); text = "1`n" })) '<D>\repo' $true
    New-NvWtBase 'the repository under a Hangul folder' @([ordered]@{ op = 'init'; dir = (U '\ud55c\uae00'); branch = 'main' }; [ordered]@{ op = 'write'; file = (U '\ud55c\uae00\\a.txt'); text = "one`n" }; [ordered]@{ op = 'commit'; dir = (U '\ud55c\uae00'); name = 'c1' }) (U '<D>\\\ud55c\uae00')
    New-NvWtBase 'a repository folder with a dot in its name' @([ordered]@{ op = 'init'; dir = 'my.repo'; branch = 'main' }; [ordered]@{ op = 'write'; file = 'my.repo\a.txt'; text = "one`n" }; [ordered]@{ op = 'commit'; dir = 'my.repo'; name = 'c1' }) '<D>\my.repo'
    New-NvWtBase 'a repository folder with spaces' @([ordered]@{ op = 'init'; dir = 'my repo'; branch = 'main' }; [ordered]@{ op = 'write'; file = 'my repo\a.txt'; text = "one`n" }; [ordered]@{ op = 'commit'; dir = 'my repo'; name = 'c1' }) '<D>\my repo'
    # --- Initialize-ChatqWorktree --------------------------------------------------
    New-NvWtInit 'made from a repository' $main (New-NvWtJob)
    New-NvWtInit 'made, the job names its own home' $main (New-NvWtJob @{ home = '<D>\homes\h1' })
    New-NvWtInit 'made, an empty home is the default' $main (New-NvWtJob @{ home = '' })
    New-NvWtInit 'made from a folder under the top' $sub (New-NvWtJob @{ cwd = '<D>\repo\src\app'; worktree = (New-NvWtWt '<D>\repo\src\app') })
    New-NvWtInit 'made from a detached HEAD' $detached (New-NvWtJob)
    New-NvWtInit 'made from the second commit' $two (New-NvWtJob)
    New-NvWtInit 'made, from is the top with a slash' $main (New-NvWtJob @{ worktree = (New-NvWtWt '<D>\repo\') })
    New-NvWtInit 'made from inside a linked worktree' $linked (New-NvWtJob @{ cwd = '<D>\other\side'; worktree = (New-NvWtWt '<D>\other\side') })
    New-NvWtInit 'made for a Hangul title' $main (New-NvWtJob @{ title = (U '\ud55c\uae00 \uc81c\ubaa9') })
    New-NvWtInit 'made for a title with a long slug' $main (New-NvWtJob @{ title = 'Make the failing parser tests pass in the whole tree' })
    New-NvWtInit 'made, no title' $main (New-NvWtJob $null @('title'))
    New-NvWtInit 'made, a null title' $main (New-NvWtJob @{ title = $null })
    New-NvWtInit 'made, the seq as text' $main (New-NvWtJob @{ seq = '12' })
    New-NvWtInit 'made, a big seq' $main (New-NvWtJob @{ seq = 123456 })
    New-NvWtInit 'made, no session id' $main (New-NvWtJob $null @('sessionId'))
    New-NvWtInit 'made, a worktree of the job''s own fields kept' $main (New-NvWtJob @{ worktree = (New-NvWtWt '<D>\repo' @{ extra = 'kept'; baseRef = 'old' }) })
    New-NvWtInit 'made, no repo or sub field' $main (New-NvWtJob @{ worktree = [ordered]@{ from = '<D>\repo' } })
    New-NvWtInit 'made, a worktree field of an empty path' $main (New-NvWtJob @{ worktree = (New-NvWtWt '<D>\repo' @{ path = '' }) })
    New-NvWtInit 'made, a worktree field of a null path' $main (New-NvWtJob @{ worktree = (New-NvWtWt '<D>\repo' @{ path = $null }) })
    New-NvWtInit 'made, the job has a cwd of its own' $main (New-NvWtJob @{ cwd = 'D:\elsewhere' })
    New-NvWtInit 'made, the home folder is already there' (@($main) + @([ordered]@{ op = 'mkdir'; dir = 'repo.chatq-worktrees' })) (New-NvWtJob)
    New-NvWtInit 'made, the home has another worktree''s folder' (@($main) + @([ordered]@{ op = 'mkdir'; dir = 'repo.chatq-worktrees\3-other' })) (New-NvWtJob)
    New-NvWtInit 'made, beside an earlier registry entry' $main (New-NvWtJob) @{ registry = '{"<D>\\old":{"repo":"<D>\\repo","branch":"chatq/1-old","base":"abc","jobId":"x","seq":1,"title":"Old","sessionId":"s0","madeAt":"earlier"}}' }
    New-NvWtInit 'made, an empty registry file' $main (New-NvWtJob) @{ registry = '' }
    New-NvWtInit 'made, a registry that is not JSON' $main (New-NvWtJob) @{ registry = 'not json' }
    New-NvWtInit 'made, a registry with a null entry' $main (New-NvWtJob) @{ registry = '{"<D>\\gone":null,"<D>\\old":{"branch":"b"}}' }
    New-NvWtInit 'made, a registry that has the same path' $main (New-NvWtJob) @{ registry = '{"<D>\\repo.chatq-worktrees\\7-fix-the-build":{"branch":"stale"},"<D>\\z":{"branch":"z"}}' }
    New-NvWtInit 'made, the registry lock held: written after 3 s' $main (New-NvWtJob) @{ hold = $true }
    New-NvWtInit 'the branch is taken: -2' (@($main) + @([ordered]@{ op = 'git'; dir = 'repo'; args = @('branch', 'chatq/7-fix-the-build') })) (New-NvWtJob)
    New-NvWtInit 'the folder is taken: -2' (@($main) + @([ordered]@{ op = 'mkdir'; dir = 'repo.chatq-worktrees\7-fix-the-build' })) (New-NvWtJob)
    New-NvWtInit 'the branch and the folder of -2 are taken: -3' (@($main) + @([ordered]@{ op = 'git'; dir = 'repo'; args = @('branch', 'chatq/7-fix-the-build') }; [ordered]@{ op = 'mkdir'; dir = 'repo.chatq-worktrees\7-fix-the-build-2' })) (New-NvWtJob)
    $nine = @($main) + @(1..9 | ForEach-Object { [ordered]@{ op = 'git'; dir = 'repo'; args = @('branch', "chatq/7-fix-the-build$(if ($_ -gt 1) { "-$_" })") } })
    New-NvWtInit 'all nine are taken' $nine (New-NvWtJob)
    $eight = @($main) + @(1..8 | ForEach-Object { [ordered]@{ op = 'git'; dir = 'repo'; args = @('branch', "chatq/7-fix-the-build$(if ($_ -gt 1) { "-$_" })") } })
    New-NvWtInit 'eight are taken: -9' $eight (New-NvWtJob)
    New-NvWtInit 'a branch of another seq does not count' (@($main) + @([ordered]@{ op = 'git'; dir = 'repo'; args = @('branch', 'chatq/8-fix-the-build') })) (New-NvWtJob)
    New-NvWtInit 'a branch with the slug as a prefix does not count' (@($main) + @([ordered]@{ op = 'git'; dir = 'repo'; args = @('branch', 'chatq/7-fix-the-build-and-more') })) (New-NvWtJob)
    New-NvWtInit 'no worktree field' $main (New-NvWtJob $null @('worktree'))
    New-NvWtInit 'a null worktree field' $main (New-NvWtJob @{ worktree = $null })
    New-NvWtInit 'an empty worktree field' $main (New-NvWtJob @{ worktree = '' })
    New-NvWtInit 'a false worktree field' $main (New-NvWtJob @{ worktree = $false })
    New-NvWtInit 'reused: its folder is there' (@($main) + @([ordered]@{ op = 'mkdir'; dir = 'wt' })) (New-NvWtJob @{ worktree = (New-NvWtWt '<D>\repo' @{ branch = 'chatq/7-x'; path = '<D>\wt'; base = 'abc'; baseRef = 'main'; madeAt = 'then' }) })
    New-NvWtInit 'reused: no branch in the field' (@($main) + @([ordered]@{ op = 'mkdir'; dir = 'wt' })) (New-NvWtJob @{ worktree = (New-NvWtWt '<D>\repo' @{ path = '<D>\wt' }) })
    New-NvWtInit 'reused: a file is not a folder' (@($main) + @([ordered]@{ op = 'write'; file = 'wt'; text = 'x' })) (New-NvWtJob @{ worktree = (New-NvWtWt '<D>\repo' @{ branch = 'b'; path = '<D>\wt' }) })
    New-NvWtInit 'its folder is gone' $main (New-NvWtJob @{ worktree = (New-NvWtWt '<D>\repo' @{ branch = 'b'; path = '<D>\gone' }) })
    New-NvWtInit 'not a repository' $plain (New-NvWtJob @{ worktree = (New-NvWtWt '<D>\plain') }) @{ repo = 'plain' }
    New-NvWtInit 'a folder that is not there' $main (New-NvWtJob @{ worktree = (New-NvWtWt '<D>\nowhere') })
    New-NvWtInit 'no commit yet' $nocommit (New-NvWtJob)
    New-NvWtInit 'a folder not in HEAD' $sub (New-NvWtJob @{ worktree = (New-NvWtWt '<D>\repo\untracked') })
    New-NvWtInit 'the home is a file: git cannot add' (@($main) + @([ordered]@{ op = 'write'; file = 'repo.chatq-worktrees'; text = 'x' })) (New-NvWtJob)
    New-NvWtInit 'git cannot add and the home it made is taken away' (@($main) + @([ordered]@{ op = 'write'; file = 'repo\.git\worktrees'; text = 'x' })) (New-NvWtJob)
    # --- .worktreeinclude ----------------------------------------------------------
    # a repository whose HEAD holds .gitignore, .worktreeinclude and what else
    # $Head writes; $After is written once that is committed
    function New-NvWtIncl([string]$Ignore, [string]$List, [string[]]$After, $Head = @()) {
        @([ordered]@{ op = 'init'; dir = 'repo'; branch = 'main' }
            [ordered]@{ op = 'write'; file = 'repo\.gitignore'; text = $Ignore }
            [ordered]@{ op = 'write'; file = 'repo\.worktreeinclude'; text = $List }
            [ordered]@{ op = 'write'; file = 'repo\a.txt'; text = "one`n" }) +
        @($Head) +
        @([ordered]@{ op = 'commit'; dir = 'repo'; name = 'c1' }) +
        @($After | ForEach-Object { [ordered]@{ op = 'write'; file = "repo\$_"; text = "secret $_`n" } })
    }
    $ko = U '\ud55c\uae00 \uc124\uc815'
    $inclAll = @(New-NvWtIncl ".env`nsecrets/`nwith space/`n$ko/`nlinked/`nlocal.cfg`nkept.local`n" ".env`nsecrets/`nwith space/a b.txt`n$ko/`nlinked/`nlocal.cfg`nlater.cfg`nplain.txt`na.txt`n" @() @([ordered]@{ op = 'write'; file = 'repo\local.cfg'; text = "head`n" }; [ordered]@{ op = 'git'; dir = 'repo'; args = @('add', '-f', 'local.cfg') })) + @(
        [ordered]@{ op = 'git'; dir = 'repo'; args = @('rm', '-q', '--cached', 'local.cfg') }
        foreach ($f in '.env', 'sub\.env', 'secrets\s.json', 'with space\a b.txt', "$ko\$ko .env", 'local.cfg', 'plain.txt', 'kept.local', 'later.cfg') { [ordered]@{ op = 'write'; file = "repo\$f"; text = "secret $f`n" } }
        [ordered]@{ op = 'write'; file = 'repo\.gitignore'; text = ".env`nsecrets/`nwith space/`n$ko/`nlinked/`nlocal.cfg`nkept.local`nlater.cfg`n" }
        [ordered]@{ op = 'write'; file = 'elsewhere\out.txt'; text = "outside`n" }
        [ordered]@{ op = 'junction'; dir = 'repo\linked'; target = 'elsewhere' })
    New-NvWtInit 'include: ignored and listed are copied, the rest left' $inclAll (New-NvWtJob)
    New-NvWtInit 'include: one file' (New-NvWtIncl ".env`n" ".env`n" @('.env')) (New-NvWtJob)
    New-NvWtInit 'include: nothing matches' (New-NvWtIncl ".env`n" "none.txt`n" @('.env')) (New-NvWtJob)
    New-NvWtInit 'include: no list' (@($main) + @([ordered]@{ op = 'write'; file = 'repo\.gitignore'; text = ".env`n" }; [ordered]@{ op = 'write'; file = 'repo\.env'; text = "x`n" })) (New-NvWtJob)
    New-NvWtInit 'include: the list not committed, a folder under the top' (@($sub) + @(
            [ordered]@{ op = 'write'; file = 'repo\.git\info\exclude'; text = "*.env`n" }
            [ordered]@{ op = 'write'; file = 'repo\.worktreeinclude'; text = "*.env`n" }
            [ordered]@{ op = 'write'; file = 'repo\top.env'; text = "1`n" }
            [ordered]@{ op = 'write'; file = 'repo\src\app\deep.env'; text = "2`n" })) (New-NvWtJob @{ cwd = '<D>\repo\src\app'; worktree = (New-NvWtWt '<D>\repo\src\app') })
    New-NvWtInit 'include: a repository inside is not its files' (@(New-NvWtIncl "inner/`n.env`n" "inner/`n.env`n" @('.env', 'inner\f.txt')) + @([ordered]@{ op = 'init'; dir = 'repo\inner'; branch = 'main' })) (New-NvWtJob)
    New-NvWtInit 'include: seven the worktree would not ignore, one copied' (@(New-NvWtIncl ".env`n" ".env`n*.cfg`n" @('.env')) + @(
            [ordered]@{ op = 'write'; file = 'repo\.gitignore'; text = ".env`n*.cfg`n" }
            foreach ($n in 1..7) { [ordered]@{ op = 'write'; file = "repo\f$n.cfg"; text = "$n`n" } })) (New-NvWtJob)
    New-NvWtInit 'include: all taken back' (@(New-NvWtIncl "x`n" "*.cfg`n" @()) + @(
            [ordered]@{ op = 'write'; file = 'repo\.gitignore'; text = "*.cfg`n" }
            [ordered]@{ op = 'write'; file = 'repo\f.cfg'; text = "1`n" })) (New-NvWtJob)
    # --- Reset-ChatqLostWorktree ---------------------------------------------------
    function New-NvWtReset([string]$Name, $Setup, $Job, $More = $null) {
        $in = [ordered]@{ kind = 'reset'; setup = $Setup; job = $Job; repo = 'repo'; registry = $null }
        if ($More) { foreach ($k in @($More.Keys | Sort-Object)) { $in[$k] = $More[$k] } }
        New-NvWtCase "reset: $Name" $in
    }
    $madeWt = @($two) + @(
        [ordered]@{ op = 'git'; dir = 'repo'; args = @('worktree', 'add', '-q', '-b', 'chatq/7-fix', '<D>\repo.chatq-worktrees\7-fix', 'HEAD') }
    )
    $lostWt = @($madeWt) + @([ordered]@{ op = 'rm'; dir = 'repo.chatq-worktrees\7-fix' })
    function New-NvWtLostJob($More = $null, [string[]]$Drop = @(), $WtMore = $null, [string[]]$WtDrop = @()) {
        $w = [ordered]@{
            from = '<D>\repo'; repo = '<D>\repo'; sub = ''; branch = 'chatq/7-fix'; path = '<D>\repo.chatq-worktrees\7-fix'
            base = '<c2>'; baseRef = 'main'; madeAt = 'then'
        }
        if ($WtMore) { foreach ($k in @($WtMore.Keys | Sort-Object)) { $w[$k] = $WtMore[$k] } }
        foreach ($k in $WtDrop) { $w.Remove($k) }
        $j = New-NvWtJob @{ cwd = '<D>\repo.chatq-worktrees\7-fix'; group = 'D--wt'; worktree = $w }
        if ($More) { foreach ($k in @($More.Keys | Sort-Object)) { $j[$k] = $More[$k] } }
        foreach ($k in $Drop) { $j.Remove($k) }
        return $j
    }
    $regLost = '{"<D>\\repo.chatq-worktrees\\7-fix":{"branch":"chatq/7-fix"},"<D>\\keep":{"branch":"keep"}}'
    New-NvWtReset 'lost: pruned, the branch dropped, the job as queued' $lostWt (New-NvWtLostJob) @{ registry = $regLost }
    New-NvWtReset 'lost, the only registry entry: the file goes' $lostWt (New-NvWtLostJob) @{ registry = '{"<D>\\repo.chatq-worktrees\\7-fix":{"branch":"chatq/7-fix"}}' }
    New-NvWtReset 'lost, no registry' $lostWt (New-NvWtLostJob)
    New-NvWtReset 'lost, the job names its own home' $lostWt (New-NvWtLostJob @{ home = '<D>\homes\h1' })
    New-NvWtReset 'lost, the branch moved on: kept' (@($lostWt) + @([ordered]@{ op = 'git'; dir = 'repo'; args = @('branch', '-f', 'chatq/7-fix', 'HEAD~1') })) (New-NvWtLostJob)
    New-NvWtReset 'lost, the branch is not there' (@($lostWt) + @([ordered]@{ op = 'git'; dir = 'repo'; args = @('branch', '-D', 'chatq/7-fix') })) (New-NvWtLostJob)
    New-NvWtReset 'lost, no base in the field: the branch is kept' $lostWt (New-NvWtLostJob $null @() $null @('base'))
    New-NvWtReset 'lost, no branch in the field' $lostWt (New-NvWtLostJob $null @() $null @('branch'))
    New-NvWtReset 'lost, the repo field is gone: its from' $lostWt (New-NvWtLostJob $null @() @{ repo = '<D>\nowhere' })
    New-NvWtReset 'lost, no repo field' $lostWt (New-NvWtLostJob $null @() $null @('repo'))
    New-NvWtReset 'lost, the folder under the top is kept as sub' $lostWt (New-NvWtLostJob $null @() @{ sub = 'src\app' })
    New-NvWtReset 'not lost: its folder is there' $madeWt (New-NvWtLostJob)
    New-NvWtReset 'as queued: no path' $lostWt (New-NvWtJob)
    New-NvWtReset 'as queued: a null path' $lostWt (New-NvWtJob @{ worktree = (New-NvWtWt '<D>\repo' @{ path = $null }) })
    New-NvWtReset 'lost, but from is gone' $lostWt (New-NvWtLostJob @{ worktree = [ordered]@{ from = '<D>\nowhere'; repo = '<D>\repo'; sub = ''; branch = 'chatq/7-fix'; path = '<D>\repo.chatq-worktrees\7-fix'; base = '<c2>' } })
    New-NvWtReset 'lost, but no from' $lostWt (New-NvWtLostJob @{ worktree = [ordered]@{ repo = '<D>\repo'; branch = 'chatq/7-fix'; path = '<D>\repo.chatq-worktrees\7-fix'; base = '<c2>' } })
    New-NvWtReset 'no worktree field' $lostWt (New-NvWtJob $null @('worktree'))
    New-NvWtReset 'a null worktree field' $lostWt (New-NvWtJob @{ worktree = $null })
    # --- Get-ChatqWorktreeStatus ---------------------------------------------------
    $wtMade = @($two) + @([ordered]@{ op = 'git'; dir = 'repo'; args = @('worktree', 'add', '-q', '-b', 'chatq/7-fix', '<D>\wt', 'HEAD~1') })
    $wtEntry = [ordered]@{ Path = '<D>\wt'; repo = '<D>\repo'; branch = 'chatq/7-fix'; base = '<c1>' }
    function New-NvWtStatus([string]$Name, $Setup, $Entry, $More = $null) {
        $in = [ordered]@{ kind = 'status'; setup = $Setup; entry = $Entry; registry = $null }
        if ($More) { foreach ($k in @($More.Keys | Sort-Object)) { $in[$k] = $More[$k] } }
        New-NvWtCase "status: $Name" $in
    }
    New-NvWtStatus 'clean, no commits' $wtMade $wtEntry
    New-NvWtStatus 'as a job holds it (path in lower case)' $wtMade ([ordered]@{ path = '<D>\wt'; repo = '<D>\repo'; branch = 'chatq/7-fix'; base = '<c1>' })
    New-NvWtStatus 'a change and an untracked file' (@($wtMade) + @([ordered]@{ op = 'write'; file = 'wt\a.txt'; text = "changed`n" }; [ordered]@{ op = 'write'; file = 'wt\n.txt'; text = "n`n" })) $wtEntry
    $wtIgn = @(
        [ordered]@{ op = 'init'; dir = 'repo'; branch = 'main' }
        [ordered]@{ op = 'write'; file = 'repo\.gitignore'; text = "*.log`n" }
        [ordered]@{ op = 'write'; file = 'repo\a.txt'; text = "one`n" }
        [ordered]@{ op = 'commit'; dir = 'repo'; name = 'c1' }
        [ordered]@{ op = 'git'; dir = 'repo'; args = @('worktree', 'add', '-q', '-b', 'chatq/7-fix', '<D>\wt', 'HEAD') }
        [ordered]@{ op = 'write'; file = 'wt\debug.log'; text = "x`n" }
        [ordered]@{ op = 'write'; file = 'wt\build\out.log'; text = "x`n" }
    )
    New-NvWtStatus 'ignored files are not changes' $wtIgn $wtEntry
    New-NvWtStatus 'ignored files and a change' (@($wtIgn) + @([ordered]@{ op = 'write'; file = 'wt\a.txt'; text = "changed`n" })) $wtEntry
    New-NvWtStatus 'a commit past the base' (@($wtMade) + @([ordered]@{ op = 'write'; file = 'wt\w.txt'; text = "w`n" }; [ordered]@{ op = 'commit'; dir = 'wt'; name = 'w1' })) $wtEntry
    New-NvWtStatus 'two commits and a change' (@($wtMade) + @([ordered]@{ op = 'write'; file = 'wt\w.txt'; text = "w`n" }; [ordered]@{ op = 'commit'; dir = 'wt'; name = 'w1' }; [ordered]@{ op = 'write'; file = 'wt\w.txt'; text = "w2`n" }; [ordered]@{ op = 'commit'; dir = 'wt'; name = 'w2' }; [ordered]@{ op = 'write'; file = 'wt\a.txt'; text = "z`n" })) $wtEntry
    New-NvWtStatus 'the base is the tip: no commits' $wtMade ([ordered]@{ Path = '<D>\wt'; repo = '<D>\repo'; branch = 'chatq/7-fix'; base = '<c1>' })
    New-NvWtStatus 'the folder is gone' (@($wtMade) + @([ordered]@{ op = 'rm'; dir = 'wt' })) $wtEntry
    New-NvWtStatus 'the folder is gone and so is the branch' (@($wtMade) + @([ordered]@{ op = 'rm'; dir = 'wt' }; [ordered]@{ op = 'git'; dir = 'repo'; args = @('worktree', 'prune') }; [ordered]@{ op = 'git'; dir = 'repo'; args = @('branch', '-D', 'chatq/7-fix') })) $wtEntry
    New-NvWtStatus 'the branch is gone, the folder is there' (@($wtMade) + @([ordered]@{ op = 'git'; dir = 'repo'; args = @('worktree', 'remove', '--force', '<D>\wt') }; [ordered]@{ op = 'git'; dir = 'repo'; args = @('branch', '-D', 'chatq/7-fix') }; [ordered]@{ op = 'mkdir'; dir = 'wt' })) $wtEntry
    New-NvWtStatus 'the folder is there but is no worktree' (@($wtMade) + @([ordered]@{ op = 'mkdir'; dir = 'nogit' })) ([ordered]@{ Path = '<D>\nogit'; repo = '<D>\repo'; branch = 'chatq/7-fix'; base = '<c1>' })
    New-NvWtStatus 'the base is not a commit' $wtMade ([ordered]@{ Path = '<D>\wt'; repo = '<D>\repo'; branch = 'chatq/7-fix'; base = 'nothere' })
    New-NvWtStatus 'the repo is gone' $wtMade ([ordered]@{ Path = '<D>\wt'; repo = '<D>\nowhere'; branch = 'chatq/7-fix'; base = '<c1>' })
    New-NvWtStatus 'no path' $wtMade ([ordered]@{ repo = '<D>\repo'; branch = 'chatq/7-fix'; base = '<c1>' })
    New-NvWtStatus 'a null path' $wtMade ([ordered]@{ Path = $null; repo = '<D>\repo'; branch = 'chatq/7-fix'; base = '<c1>' })
    New-NvWtStatus 'a path that is a file' (@($wtMade) + @([ordered]@{ op = 'write'; file = 'f.txt'; text = 'x' })) ([ordered]@{ Path = '<D>\f.txt'; repo = '<D>\repo'; branch = 'chatq/7-fix'; base = '<c1>' })
    New-NvWtStatus 'the branch of a Hangul name' (@($wtMade) + @([ordered]@{ op = 'git'; dir = 'repo'; args = @('branch', (U 'chatq/\ud55c')) })) ([ordered]@{ Path = '<D>\wt'; repo = '<D>\repo'; branch = (U 'chatq/\ud55c'); base = '<c1>' })
    New-NvWtStatus 'a changed file with a Hangul name' (@($wtMade) + @([ordered]@{ op = 'write'; file = (U 'wt\\\ud55c.txt'); text = "n`n" })) $wtEntry
    # --- Format-ChatqWorktreeWork --------------------------------------------------
    foreach ($c in 0, 1, 2, 11) {
        foreach ($m in 0, 1, 2, 30) {
            New-NvWtCase "work: $c commits, $m changes" ([ordered]@{ kind = 'work'; setup = @(); status = [ordered]@{ commits = $c; changes = $m } })
        }
    }
    New-NvWtCase 'work: the counts as text' ([ordered]@{ kind = 'work'; setup = @(); status = [ordered]@{ commits = '3'; changes = '1' } })
    New-NvWtCase 'work: no counts' ([ordered]@{ kind = 'work'; setup = @(); status = [ordered]@{} })
    # --- Set-ChatqWorktreeEntry ----------------------------------------------------
    function New-NvWtEntry([string]$Name, $Reg, $Path, $Entry, [bool]$Hold = $false) {
        New-NvWtCase "entry: $Name" ([ordered]@{ kind = 'entry'; setup = @(); registry = $Reg; path = $Path; entry = $Entry; hold = $Hold })
    }
    $e1 = [ordered]@{ repo = '<D>\repo'; branch = 'chatq/1-a'; base = 'abc'; jobId = 'j1'; seq = 1; title = 'A'; sessionId = 's1'; madeAt = 'then' }
    $r2 = '{"<D>\\a":{"branch":"a"},"<D>\\b":{"branch":"b"}}'
    New-NvWtEntry 'added to no file' $null '<D>\w1' $e1
    New-NvWtEntry 'added to an empty file' '' '<D>\w1' $e1
    New-NvWtEntry 'added to a file that is not JSON' 'nope' '<D>\w1' $e1
    New-NvWtEntry 'added after two' $r2 '<D>\w1' $e1
    New-NvWtEntry 'replaced in place' $r2 '<D>\a' $e1
    New-NvWtEntry 'replaced, the path in other case is another' $r2 '<D>\A' $e1
    New-NvWtEntry 'dropped' $r2 '<D>\a' $null
    New-NvWtEntry 'dropped, the last one: the file goes' '{"<D>\\a":{"branch":"a"}}' '<D>\a' $null
    New-NvWtEntry 'dropped, not there: nothing written' $r2 '<D>\zz' $null
    New-NvWtEntry 'dropped from no file' $null '<D>\a' $null
    New-NvWtEntry 'dropped, the path in other case is not it' $r2 '<D>\A' $null
    New-NvWtEntry 'a null entry in the file goes' '{"<D>\\a":null,"<D>\\b":{"branch":"b"}}' '<D>\w1' $e1
    New-NvWtEntry 'a null entry in the file, the last one dropped' '{"<D>\\a":null,"<D>\\b":{"branch":"b"}}' '<D>\b' $null
    New-NvWtEntry 'an entry that is a text is kept' '{"<D>\\a":"text","<D>\\b":3}' '<D>\w1' $e1
    New-NvWtEntry 'an entry with a list and a nested object' '{"<D>\\a":{"branch":"a","list":[1,2],"deep":{"k":"v"}}}' '<D>\w1' $e1
    New-NvWtEntry 'an entry with Hangul' '{"<D>\\a":{"title":"\ud55c\uae00"}}' '<D>\w1' $e1
    New-NvWtEntry 'a path with Hangul' $null (U '<D>\\\ud55c\uae00') $e1
    New-NvWtEntry 'the lock held: written after 3 s' $r2 '<D>\w1' $e1 $true
    New-NvWtEntry 'the lock held, a drop' $r2 '<D>\a' $null $true
} -Expect {
    param($In, $Name)
    switch ([string]$In.kind) {
        'slug' { return [ordered]@{ value = (ConvertTo-ChatqBranchSlug ([string]$In.title)) } }
        'base' { return (Invoke-NvWtBase $In $Name) }
        'init' { return (Invoke-NvWtInit $In $Name) }
        'reset' { return (Invoke-NvWtReset $In $Name) }
        'status' { return (Invoke-NvWtStatus $In $Name) }
        'entry' { return (Invoke-NvWtEntry $In $Name) }
        'work' {
            $wtS = @{}
            foreach ($p in $In.status.PSObject.Properties) { $wtS[$p.Name] = $p.Value }
            return [ordered]@{ value = (Format-ChatqWorktreeWork $wtS) }
        }
        default { throw "worktree: no kind '$($In.kind)'" }
    }
}
