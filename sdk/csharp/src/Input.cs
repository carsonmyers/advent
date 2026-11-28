namespace Adv;

/// <summary>
/// The puzzle input: the raw text of stdin (UTF-8, BOM removed), with the kit's input-shaping
/// functions as methods (<c>input.Lines()</c>, <c>input.Grid()</c>, <c>input.Ints()</c>, ...).
/// Converts implicitly to <see cref="string"/>.
/// </summary>
public sealed class Input
{
    public string Text { get; }

    public Input(string text) => Text = text;

    public static implicit operator string(Input input) => input.Text;

    public override string ToString() => Text;

    /// <summary><see cref="Kit.Lines"/>: lines without terminators, trailing empty lines dropped.</summary>
    public string[] Lines() => Kit.Lines(Text);

    /// <summary><see cref="Kit.Blocks"/>: blank-line separated blocks.</summary>
    public string[] Blocks() => Kit.Blocks(Text);

    /// <summary><see cref="Kit.Sections"/> (an alias of <see cref="Blocks"/>).</summary>
    public string[] Sections() => Kit.Blocks(Text);

    /// <summary><see cref="Kit.Words"/>: whitespace-separated words.</summary>
    public string[] Words() => Kit.Words(Text);

    /// <summary><see cref="Kit.Chars"/>: the Unicode scalar values.</summary>
    public string[] Chars() => Kit.Chars(Text);

    /// <summary><see cref="Kit.Ints"/>: every integer, signs handled.</summary>
    public long[] Ints() => Kit.Ints(Text);

    /// <summary><see cref="Kit.Uints"/>: every run of digits.</summary>
    public long[] Uints() => Kit.Uints(Text);

    /// <summary><see cref="Kit.Floats"/>: every decimal number.</summary>
    public double[] Floats() => Kit.Floats(Text);

    /// <summary><see cref="Kit.IntRows"/>: the integers of each line.</summary>
    public long[][] IntRows() => Kit.IntRows(Text);

    /// <summary><see cref="Kit.Grid"/>: a char grid.</summary>
    public Grid<char> Grid() => Kit.Grid(Text);

    /// <summary><see cref="Kit.DigitGrid"/>: a grid of digit values (-1 for non-digits).</summary>
    public Grid<int> DigitGrid() => Kit.DigitGrid(Text);

    /// <summary><see cref="Kit.ParseLines"/>: <paramref name="pattern"/> matched against each line.</summary>
    public Parsed?[] ParseLines(string pattern) => Kit.ParseLines(pattern, Text);
}
