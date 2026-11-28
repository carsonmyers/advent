namespace Adv;

/// <summary>
/// The puzzle input: the raw text of stdin (UTF-8, BOM removed), with the kit's input-shaping
/// functions as methods. Converts implicitly to <see cref="string"/>.
/// </summary>
public sealed class Input
{
    public string Text { get; }

    public Input(string text) => Text = text;

    public static implicit operator string(Input input) => input.Text;

    public override string ToString() => Text;

    /// <summary><see cref="Kit.Lines"/>: lines without terminators, trailing empty lines dropped.</summary>
    public string[] Lines() => Kit.Lines(Text);
}
