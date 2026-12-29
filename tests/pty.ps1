# tests/pty.ps1: a pseudo-console to type into, dot-sourced by the sections
# that answer chatq-cli's questions (thin, id-pick). Never the real keyboard.
if (-not ('ChatqTestPty' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Text;
using System.Threading;
using System.Diagnostics;
using System.Text.RegularExpressions;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
public sealed class ChatqTestPty : IDisposable {
    [StructLayout(LayoutKind.Sequential)] struct COORD { public short X; public short Y; }
    [StructLayout(LayoutKind.Sequential)] struct STARTUPINFO {
        public int cb; public IntPtr lpReserved, lpDesktop, lpTitle;
        public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
        public short wShowWindow, cbReserved2; public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
    }
    [StructLayout(LayoutKind.Sequential)] struct STARTUPINFOEX { public STARTUPINFO StartupInfo; public IntPtr lpAttributeList; }
    [StructLayout(LayoutKind.Sequential)] struct PROCESS_INFORMATION { public IntPtr hProcess, hThread; public int dwProcessId, dwThreadId; }
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool CreatePipe(out IntPtr r, out IntPtr w, IntPtr sa, int size);
    [DllImport("kernel32.dll")] static extern int CreatePseudoConsole(COORD size, IntPtr hIn, IntPtr hOut, uint flags, out IntPtr hpc);
    [DllImport("kernel32.dll")] static extern void ClosePseudoConsole(IntPtr hpc);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool InitializeProcThreadAttributeList(IntPtr list, int count, int flags, ref IntPtr size);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool UpdateProcThreadAttribute(IntPtr list, uint flags, IntPtr attr, IntPtr value, IntPtr size, IntPtr prev, IntPtr ret);
    [DllImport("kernel32.dll")] static extern void DeleteProcThreadAttributeList(IntPtr list);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessW(string app, StringBuilder cmd, IntPtr pa, IntPtr ta, bool inherit, uint flags, IntPtr env, string cwd, ref STARTUPINFOEX si, out PROCESS_INFORMATION pi);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
    [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr h, out uint code);
    [DllImport("kernel32.dll")] static extern bool TerminateProcess(IntPtr h, uint code);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);

    IntPtr hpc, process, list;
    readonly FileStream input, output;
    readonly StringBuilder said = new StringBuilder();
    readonly Thread reader;

    public ChatqTestPty(string commandLine, string cwd) {
        IntPtr inRead, inWrite, outRead, outWrite;
        if (!CreatePipe(out inRead, out inWrite, IntPtr.Zero, 0) || !CreatePipe(out outRead, out outWrite, IntPtr.Zero, 0)) throw new InvalidOperationException("pipe");
        COORD size; size.X = 200; size.Y = 50;
        int hr = CreatePseudoConsole(size, inRead, outWrite, 0, out hpc);
        CloseHandle(inRead); CloseHandle(outWrite);
        if (hr != 0) throw new InvalidOperationException("CreatePseudoConsole " + hr);
        input = new FileStream(new SafeFileHandle(inWrite, true), FileAccess.Write);
        output = new FileStream(new SafeFileHandle(outRead, true), FileAccess.Read);
        reader = new Thread(Read); reader.IsBackground = true; reader.Start();
        IntPtr bytes = IntPtr.Zero;
        InitializeProcThreadAttributeList(IntPtr.Zero, 1, 0, ref bytes);
        list = Marshal.AllocHGlobal(bytes);
        if (!InitializeProcThreadAttributeList(list, 1, 0, ref bytes)) throw new InvalidOperationException("attribute list");
        if (!UpdateProcThreadAttribute(list, 0, (IntPtr)0x00020016, hpc, (IntPtr)IntPtr.Size, IntPtr.Zero, IntPtr.Zero)) throw new InvalidOperationException("attribute");
        STARTUPINFOEX si = new STARTUPINFOEX();
        si.StartupInfo.cb = Marshal.SizeOf(typeof(STARTUPINFOEX));
        // no handles of this process's own: the child's are the pseudo-console's
        si.StartupInfo.dwFlags = 0x100;
        si.lpAttributeList = list;
        PROCESS_INFORMATION pi;
        if (!CreateProcessW(null, new StringBuilder(commandLine), IntPtr.Zero, IntPtr.Zero, false, 0x00080000, IntPtr.Zero, cwd, ref si, out pi)) throw new InvalidOperationException("start " + Marshal.GetLastWin32Error());
        process = pi.hProcess; CloseHandle(pi.hThread);
    }

    void Read() {
        byte[] buf = new byte[4096]; char[] chars = new char[8192];
        Decoder d = new UTF8Encoding(false).GetDecoder();
        try {
            int n;
            while ((n = output.Read(buf, 0, buf.Length)) > 0) {
                int c = d.GetChars(buf, 0, n, chars, 0);
                lock (said) said.Append(chars, 0, c);
            }
        }
        catch (IOException) { }
        catch (ObjectDisposedException) { }
    }

    public string Text {
        get { lock (said) return Regex.Replace(said.ToString(), "\u001b\\][^\u0007\u001b]*(\u0007|\u001b\\\\)|\u001b\\[[0-9;?]*[ -/]*[@-~]", ""); }
    }

    public bool WaitFor(string text, int ms) {
        Stopwatch t = Stopwatch.StartNew();
        while (!Text.Contains(text)) { if (t.ElapsedMilliseconds > ms) return false; Thread.Sleep(20); }
        return true;
    }

    public void Send(string keys) {
        byte[] b = new UTF8Encoding(false).GetBytes(keys);
        input.Write(b, 0, b.Length); input.Flush();
        // apart: a lone Esc is one only when nothing follows it at once
        Thread.Sleep(150);
    }

    // the exit code, or -1 while it still runs
    public int Exit(int ms) {
        if (WaitForSingleObject(process, (uint)ms) != 0) return -1;
        uint code; GetExitCodeProcess(process, out code); return (int)code;
    }

    public void Dispose() {
        // only the process this object started
        if (WaitForSingleObject(process, 0) != 0) TerminateProcess(process, 1);
        ClosePseudoConsole(hpc);
        reader.Join(2000);
        input.Dispose(); output.Dispose();
        DeleteProcThreadAttributeList(list); Marshal.FreeHGlobal(list);
        CloseHandle(process);
    }
}
'@
}
