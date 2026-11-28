using System.Collections.Generic;

namespace Adv;

/// <summary>
/// The adv kit (sdk/spec/KIT.md), PascalCase. At tier 1 it holds only the input-shaping basics;
/// the rest of KIT.md arrives with tier 3.
/// </summary>
public static partial class Kit
{
    /// <summary>
    /// Split on <c>\n</c>, strip one trailing <c>\r</c> per line, and drop trailing empty lines.
    /// Interior empty lines are kept. <c>"a\nb\n"</c> and <c>"a\nb"</c> both give 2 lines, <c>""</c> gives 0.
    /// </summary>
    public static string[] Lines(string text)
    {
        var parts = text.Split('\n');
        var lines = new List<string>(parts.Length);
        foreach (var p in parts)
            lines.Add(p.EndsWith('\r') ? p[..^1] : p);
        int n = lines.Count;
        while (n > 0 && lines[n - 1].Length == 0) n--;
        return lines.GetRange(0, n).ToArray();
    }
}
