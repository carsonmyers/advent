using System;
using System.Collections.Generic;
using System.Text;

namespace Adv;

/// <summary>
/// A node of the <c>layout</c> tree: a view, or a split of children (<c>h</c> = side by side,
/// <c>v</c> = stacked) with optional relative weights. Build it with <see cref="Layout"/>.
/// </summary>
public sealed class LayoutNode : IJsonValue
{
    public string? ViewId { get; }
    /// <summary><c>"h"</c> or <c>"v"</c> for a split; null for a view leaf.</summary>
    public string? Split { get; }
    public IReadOnlyList<LayoutNode> Children { get; }
    public IReadOnlyList<double>? Weights { get; }

    private LayoutNode(string? viewId, string? split, IReadOnlyList<LayoutNode> children, IReadOnlyList<double>? weights)
    {
        ViewId = viewId;
        Split = split;
        Children = children;
        Weights = weights;
    }

    internal static LayoutNode OfView(string id) => new(id, null, Array.Empty<LayoutNode>(), null);

    internal static LayoutNode OfSplit(string dir, object[] children) =>
        new(null, dir, Array.ConvertAll(children, Layout.Node), null);

    /// <summary>The same split with relative sizes for its children (one weight per child).</summary>
    public LayoutNode WithWeights(params double[] weights) => new(ViewId, Split, Children, weights);

    public object? ToJson() => new RawJson(ToString());

    public override string ToString()
    {
        var sb = new StringBuilder();
        Write(sb);
        return sb.ToString();
    }

    private void Write(StringBuilder sb)
    {
        if (Split is null)
        {
            sb.Append("{\"view\":");
            Json.WriteString(sb, ViewId ?? "");
            sb.Append('}');
            return;
        }
        sb.Append("{\"split\":");
        Json.WriteString(sb, Split);
        sb.Append(",\"children\":[");
        for (int i = 0; i < Children.Count; i++)
        {
            if (i > 0) sb.Append(',');
            Children[i].Write(sb);
        }
        sb.Append(']');
        if (Weights is { Count: > 0 } w)
        {
            sb.Append(",\"weights\":");
            Json.Write(sb, w);
        }
        sb.Append('}');
    }
}

/// <summary>
/// Layout tree helpers for <see cref="Ctx.Layout(object)"/>. Children are view ids (strings), view
/// handles, or nodes: <c>ctx.Layout(Layout.Row("map", Layout.Column("regs", "stack")))</c>.
/// </summary>
public static class Layout
{
    public static LayoutNode View(string id) => LayoutNode.OfView(id);

    /// <summary>Children side by side.</summary>
    public static LayoutNode HSplit(params object[] children) => LayoutNode.OfSplit("h", children);

    /// <summary>Children stacked top to bottom.</summary>
    public static LayoutNode VSplit(params object[] children) => LayoutNode.OfSplit("v", children);

    /// <summary>Same as <see cref="HSplit"/>.</summary>
    public static LayoutNode Row(params object[] children) => HSplit(children);

    /// <summary>Same as <see cref="VSplit"/>.</summary>
    public static LayoutNode Column(params object[] children) => VSplit(children);

    /// <summary>A view id, a view handle or a node, as a node.</summary>
    public static LayoutNode Node(object child) => child switch
    {
        LayoutNode n => n,
        string id => LayoutNode.OfView(id),
        Adv.View { Id: { } id } => LayoutNode.OfView(id),
        Adv.View => LayoutNode.OfView(""),
        _ => throw new ArgumentException($"layout child must be a view id, a view or a LayoutNode, not {child?.GetType().Name ?? "null"}"),
    };
}
