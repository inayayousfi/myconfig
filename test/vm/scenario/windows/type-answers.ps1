# Types answers into the console that this script shares with the installer. It waits for
# answer.txt in $Directory, writes its line and Enter into the console's input, and ends with
# the run.cmd that started it, so it never takes an answer meant for the next command. Unlike
# a key press, this needs no keyboard focus, which any window that a newly installed program
# opens can take.

param([string]$Directory)

$ErrorActionPreference = 'Stop'
# Looked up first, because compiling the code below can outlast a short command.
$parent = (Get-CimInstance Win32_Process -Filter "ProcessId = $PID").ParentProcessId
$command = Get-Process -Id $parent -ErrorAction SilentlyContinue
if (-not $command) { exit }
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class InayosConsole {
    // An INPUT_RECORD that holds a KEY_EVENT_RECORD.
    [StructLayout(LayoutKind.Explicit, Size = 20, CharSet = CharSet.Unicode)]
    struct KeyInput {
        [FieldOffset(0)] public ushort EventType;
        [FieldOffset(4)] public int KeyDown;
        [FieldOffset(8)] public ushort RepeatCount;
        [FieldOffset(10)] public ushort KeyCode;
        [FieldOffset(12)] public ushort ScanCode;
        [FieldOffset(14)] public char Character;
        [FieldOffset(16)] public uint ControlKeys;
    }

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern IntPtr CreateFileW(string name, uint access, uint share, IntPtr security,
        uint creation, uint flags, IntPtr template);

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool WriteConsoleInputW(IntPtr console, KeyInput[] records, uint count,
        out uint written);

    public static void Type(string text) {
        const uint ReadWrite = 0xC0000000, Shared = 3, OpenExisting = 3;
        IntPtr console = CreateFileW("CONIN$", ReadWrite, Shared, IntPtr.Zero, OpenExisting, 0,
            IntPtr.Zero);
        if (console == new IntPtr(-1)) throw new Win32Exception();
        var records = new KeyInput[text.Length * 2];
        for (int i = 0; i < records.Length; i++) {
            char character = text[i / 2];
            records[i].EventType = 1;
            records[i].KeyDown = i % 2 == 0 ? 1 : 0;
            records[i].RepeatCount = 1;
            // The codes of Backspace and Enter are their characters.
            records[i].KeyCode = character == '\b' || character == '\r' ? character : (ushort)0;
            records[i].Character = character;
        }
        uint written;
        if (!WriteConsoleInputW(console, records, (uint)records.Length, out written))
            throw new Win32Exception();
        if (written != records.Length) throw new Exception("the console took only a part of the answer");
    }
}
'@

$answer = Join-Path $Directory 'answer.txt'
while (-not $command.HasExited) {
    if (Test-Path $answer) {
        $text = (Get-Content -Raw $answer).Trim()
        Remove-Item $answer
        # The backspaces delete what an earlier Alt+Y may have left on the line.
        [InayosConsole]::Type(("`b" * 8) + $text + "`r")
    }
    Start-Sleep -Milliseconds 300
}
