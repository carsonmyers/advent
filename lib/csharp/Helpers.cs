using System.Numerics;

namespace User;

/// <summary>
/// Your personal shared utility library for C# solutions.
///
/// It lives at lib/csharp in the adv project (project User.csproj, namespace <c>User</c>). Every
/// solution scaffolded from the C# template already references it with a <c>#:project</c>
/// directive, so any public helper you add here can be used from every solution:
/// <code>
/// using static User.Helpers;
/// ...
/// long total = Sum(numbers);
/// </code>
/// Put helpers here that you find yourself copying between days. If a helper would be useful to
/// every adv user, consider proposing it for the kit instead (sdk/spec/KIT.md, spec-first).
/// Keep it free of NuGet packages so solutions build offline.
/// </summary>
public static class Helpers
{
    /// <summary>Adds up <paramref name="xs"/> (0 when empty). An example helper: replace or extend it freely.</summary>
    public static T Sum<T>(IEnumerable<T> xs) where T : INumber<T>
    {
        T s = T.Zero;
        foreach (var x in xs) s += x;
        return s;
    }
}
