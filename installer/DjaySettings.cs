// Setup-only helper. Uses .NET Framework supplied with Windows 11.
// Never load an external DTD, copy settings from the build machine or log preference values.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Xml;
using Microsoft.Win32;

internal static class DjaySettings {
    const string Driver = "Traktor MX2 ASIO Driver";
    const string Preferences = @"Packages\59BEBC1A.djay_e3tqh12mt5rj6\LocalCache\Local\Algoriddim\djay\Preferences\com.algoriddim.djay-windows.plist";
    static readonly UTF8Encoding Utf8 = new UTF8Encoding(false, true);

    static bool Running() {
#if TESTBUILD
        return false;
#else
        foreach (Process p in Process.GetProcessesByName("djayApp")) {
            using (p) if (p.SessionId == Process.GetCurrentProcess().SessionId) return true;
        }
        return false;
#endif
    }

    static bool DriverInstalled() {
#if TESTBUILD
        return true;
#else
        using (var reg = RegistryKey.OpenBaseKey(RegistryHive.LocalMachine, RegistryView.Registry64))
        using (var key = reg.OpenSubKey(@"SOFTWARE\ASIO\" + Driver)) {
            if (key == null) return false;
            Guid clsid;
            if (!Guid.TryParse(key.GetValue("CLSID") as string, out clsid)) return false;
            using (var server = reg.OpenSubKey(@"SOFTWARE\Classes\CLSID\" + clsid.ToString("B") + @"\InprocServer32"))
                return server != null && File.Exists(server.GetValue("") as string);
        }
#endif
    }

    static XmlElement Get(XmlElement dict, string key) {
        if (dict.Name != "dict") throw new InvalidDataException();
        var children = dict.SelectNodes("*");
        var seen = new HashSet<string>(StringComparer.Ordinal);
        XmlElement found = null;
        for (int i = 0; i < children.Count; i += 2) {
            string name = children[i].InnerText;
            if (children[i].Name != "key" || i+1 >= children.Count || !seen.Add(name)
                || children[i+1].Name == "key") throw new InvalidDataException();
            if (name == key) found = (XmlElement)children[i+1];
        }
        return found;
    }

    static void Set(XmlElement dict, string key, string kind, string text) {
        var doc = dict.OwnerDocument;
        var old = Get(dict, key);
        if (old != null && old.Name == kind && old.InnerText == text) return;
        var value = doc.CreateElement(kind);
        if (text.Length != 0) value.InnerText = text;
        if (old != null) dict.ReplaceChild(value, old);
        else {
            var label = doc.CreateElement("key");
            label.InnerText = key;
            dict.AppendChild(label);
            dict.AppendChild(value);
        }
    }

    static void SetPort(XmlElement cfg, string key, string offset) {
        var port = Get(cfg,key);
        if (port == null) {
            Set(cfg,key,"dict","");
            port = Get(cfg,key);
        }
        var current = Get(port,"channelOffset");
        if (offset != "0" || current != null) Set(port,"channelOffset","integer",offset);
        Set(port,"device","string",Driver);
    }

    static void SetAudio(XmlElement root) {
        var array = Get(root,"DJAudioConfigurations");
        if (array == null) {
            Set(root,"DJAudioConfigurations","array","");
            array = Get(root,"DJAudioConfigurations");
        }
        if (array.Name != "array") throw new InvalidDataException();
        XmlElement cfg = null;
        foreach (XmlElement entry in array.SelectNodes("*")) {
            var master = Get(entry,"masterDevicePort");
            var device = master == null ? null : Get(master,"device");
            if (device != null && device.InnerText == Driver) {
                if (cfg != null) throw new InvalidDataException();
                cfg = entry;
            }
        }
        // Keep configurations for other interfaces intact. Do not select any inputs.
        if (cfg == null) cfg = root.OwnerDocument.CreateElement("dict");
        Set(cfg,"channelConfiguration","integer","0");
        Set(cfg,"mixerMode","integer","0");
        SetPort(cfg,"masterDevicePort","0");
        SetPort(cfg,"monitorDevicePort","2");
        if (array.SelectSingleNode("*") != cfg) array.PrependChild(cfg);
    }

    static XmlElement Read(string xml) {
        var doc = new XmlDocument { PreserveWhitespace = true, XmlResolver = null };
        var opts = new XmlReaderSettings { DtdProcessing = DtdProcessing.Ignore,
            XmlResolver = null, MaxCharactersInDocument = 8388608 };
        using (var reader = XmlReader.Create(new StringReader(xml), opts)) doc.Load(reader);
        var root = doc.SelectSingleNode("/plist/dict") as XmlElement;
        if (root == null || doc.SelectNodes("/plist/*").Count != 1) throw new InvalidDataException();
        return root;
    }

    static int Run(string[] args) {
        if (args.Length != 3 || (args[0] != "asio" && args[0] != "-") ||
            (args[1] != "osc" && args[1] != "-") ||
            (args[2] != "apply" && args[2] != "check")) return 10;
        bool audio = args[0] == "asio", osc = args[1] == "osc", apply = args[2] == "apply";
#if TESTBUILD
        string path = Path.Combine(Environment.CurrentDirectory, "test-djay.plist");
#else
        string path = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), Preferences);
#endif
        if (apply && Running()) return 11;
        if (!File.Exists(path)) return 12;
        if (audio && !DriverInstalled()) return 13;
        var info = new FileInfo(path);
        if (info.Length > 8388608 || (info.Attributes & FileAttributes.ReparsePoint) != 0) return 14;
        string original = Utf8.GetString(File.ReadAllBytes(path));
        string xml = original.TrimStart('\uFEFF');
        var root = Read(xml);
        string before = root.OuterXml;
        if (audio) SetAudio(root);
        if (osc) {
            Set(root,"OSCEnabled","true","");
            Set(root,"OSCSendIPAddress","string","127.0.0.1");
            Set(root,"OSCSendPort","string","10000");
            Set(root,"OSCTransmitWasRunning","true","");
        }
        if (root.OuterXml == before) return 0;
        // Keep the original declaration, plist doctype and UTF-8 BOM, if present.
        int first = original.IndexOf("<plist",StringComparison.Ordinal);
        if (first < 0) return 14;
        string result = original.Substring(0, first) + root.OwnerDocument.DocumentElement.OuterXml + "\n";
        if (Read(result.TrimStart('\uFEFF')).OuterXml != root.OuterXml) return 14;
        if (!apply) return 1;
        string stamp = Guid.NewGuid().ToString("N");
        string backup = path + ".mx2-" + stamp + ".bak";
        string stage = path + ".mx2-" + stamp + ".tmp";
        try {
            using (var f = new FileStream(stage, FileMode.CreateNew, FileAccess.Write, FileShare.None)) {
                byte[] data = Utf8.GetBytes(result);
                f.Write(data,0,data.Length);
                f.Flush(true);
            }
            if (Running() || Utf8.GetString(File.ReadAllBytes(path)) != original) return 11;
            File.Replace(stage,path,backup);
        } finally {
            if (File.Exists(stage)) File.Delete(stage);
        }
        return 2;
    }

    static int Main(string[] args) {
        try { return Run(args); }
        catch (XmlException) { return 14; }
        catch (InvalidDataException) { return 14; }
        catch (Exception) { return 15; }
    }
}
