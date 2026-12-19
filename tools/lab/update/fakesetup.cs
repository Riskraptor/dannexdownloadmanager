// A stand-in for DDM's setup in Update now's end-to-end tests (upd-win.ps1 compiles it with the
// .NET Framework's csc.exe): never a real setup, and never run outside a test copy's folder. It
// keeps the setup's side of the contract (tools/installer/mdm.iss) as DDM uses it:
//   - run as `setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /relaunch=1 /CURRENTUSER
//     /DIR="<the copy that updates>"` (or /ALLUSERS), and only so: told another folder, or none,
//     it refuses;
//   - waits until the running copy's files can be replaced (the real setup asks DDM to quit and
//     uses the Restart Manager), then puts the new files in;
//   - with /relaunch=1 starts `dannexdownloadmanager.exe /updated` once installed;
//   - ends with the setup's exit code (0 installed; 2 cancelled before installing, as when its
//     password prompt is declined).
// What it installs, where, and how it ends come from the test, through the environment:
//   MDM_FAKE_SETUP_TO    the test copy's folder (the real one reads its install folder from the
//                        registry; this one is told, so it can never reach another folder)
//   MDM_FAKE_SETUP_FROM  the folder of new files (the new program and NEW-COPY.txt)
//   MDM_FAKE_SETUP_EXIT  the exit code to end with without installing (0: install)
//   MDM_FAKE_SETUP_LOG   a file it notes what it did in
using System;
using System.Diagnostics;
using System.IO;
using System.Threading;

class FakeSetup
{
    static string log;

    static void Note(string s)
    {
        if (log != null)
            File.AppendAllText(log, DateTime.Now.ToString("HH:mm:ss.fff") + " " + s + "\r\n");
    }

    static bool SameFolder(string a, string b)
    {
        return string.Equals(Path.GetFullPath(a).TrimEnd('\\'), Path.GetFullPath(b).TrimEnd('\\'),
            StringComparison.OrdinalIgnoreCase);
    }

    static int Main(string[] args)
    {
        log = Environment.GetEnvironmentVariable("MDM_FAKE_SETUP_LOG");
        Note("started: " + string.Join(" ", args));
        string to = Environment.GetEnvironmentVariable("MDM_FAKE_SETUP_TO");
        string from = Environment.GetEnvironmentVariable("MDM_FAKE_SETUP_FROM");
        string exitText = Environment.GetEnvironmentVariable("MDM_FAKE_SETUP_EXIT") ?? "0";
        if (string.IsNullOrEmpty(to) || string.IsNullOrEmpty(from) || !Directory.Exists(to))
        {
            Note("no test folder given: refusing");
            return 1;
        }
        if (Array.IndexOf(args, "/VERYSILENT") < 0)
        {
            Note("not run silently");
            return 1;
        }
        string dir = Array.Find(args, a => a.StartsWith("/DIR="));
        bool mode = Array.IndexOf(args, "/CURRENTUSER") >= 0 || Array.IndexOf(args, "/ALLUSERS") >= 0;
        if (!mode || dir == null || !SameFolder(dir.Substring(5), to))
        {
            Note("not told which copy to update");
            return 1;
        }
        int exit = int.Parse(exitText);
        if (exit != 0)
        {
            Thread.Sleep(1500);
            Note("ends without installing: " + exit);
            return exit;
        }
        DateTime until = DateTime.Now.AddSeconds(40);
        while (true)
        {
            try
            {
                foreach (string f in Directory.GetFiles(from))
                    File.Copy(f, Path.Combine(to, Path.GetFileName(f)), true);
                break;
            }
            catch (Exception e)
            {
                if (DateTime.Now > until)
                {
                    Note("files still in use: " + e.Message);
                    return 4;
                }
                Thread.Sleep(250);
            }
        }
        Note("installed");
        if (Array.IndexOf(args, "/relaunch=1") >= 0)
        {
            Process.Start(Path.Combine(to, "dannexdownloadmanager.exe"), "/updated");
            Note("started the new copy");
        }
        return 0;
    }
}
