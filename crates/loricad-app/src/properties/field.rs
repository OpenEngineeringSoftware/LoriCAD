//! The values the Properties panel shows, one per row.

/// One editable or derived value of an entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    /// First point: a line's start, a circle's center, a rectangle's corner.
    X1,
    Y1,
    /// Second point: a line's end, a rectangle's opposite corner.
    X2,
    Y2,
    Length,
    Angle,
    Radius,
    Diameter,
    Circumference,
    /// Where an arc starts and ends, in degrees counter-clockwise from east.
    StartAngle,
    EndAngle,
    /// Number of vertices of a polyline.
    Vertices,
    Width,
    /// A rectangle's width, along its first side for a polyline that traces
    /// one (`Width` is a polyline's global width and a text's wrap width).
    RectWidth,
    /// The radius of a rectangular polyline's rounded corners.
    CornerRadius,
    /// How far a rectangular polyline's bevelled corners cut along each side.
    Chamfer,
    /// The distance between the centres of an oblong polyline's ends, and its
    /// width across.
    CenterDistance,
    OblongWidth,
    Height,
    /// For an annotation a scale zone sized: its text's height on paper, and
    /// the scale it was drawn for.
    PaperHeight,
    AnnotationScale,
    Area,
    /// What a dimension measures, before its scale factor and rounding.
    Measurement,
    /// A block reference's scale along its own x and y axes.
    ScaleX,
    ScaleY,
    /// An ellipse's radii and their ratio.
    MajorRadius,
    MinorRadius,
    RadiusRatio,
    /// Where an elliptical arc starts and ends as parameters (eccentric
    /// anomaly, in degrees), which are not the angles seen from the centre.
    StartParameter,
    EndParameter,
    /// A spline's degree, counts, shape and fit tolerance.
    Degree,
    ControlVertices,
    Knots,
    FitPoints,
    Closed,
    Periodic,
    Rational,
    FitTolerance,
    /// A hatch's fill kind, island style, pattern scale or spacing, doubling,
    /// number of boundaries and whether it follows them.
    FillKind,
    /// A gradient hatch's kind, its two colours and whether it is centred
    /// (its angle is `Angle`).
    GradientName,
    Color1,
    Color2,
    Centered,
    HatchStyle,
    Scale,
    Spacing,
    Double,
    Loops,
    Associative,
    /// A multileader's leader type, arrowhead and size, number of leader
    /// lines, landing, content kind and text frame.
    LeaderType,
    Arrowhead,
    ArrowSize,
    Lines,
    Dogleg,
    DoglegLength,
    LandingGap,
    ContentKind,
    Frame,
    /// Text's own Backwards and Upside down flags (DXF group 71).
    Backward,
    UpsideDown,
    /// A table's row and column counts and its text height.
    Rows,
    Columns,
    TextHeight,
    /// A layout viewport's scale (paper per model unit), whether its view is
    /// locked, whether it is shown, and whether an outline clips it.
    ViewScale,
    Locked,
    Shown,
    Clipped,
    /// A picture's levels, from 0 to 100, and whether the background of a
    /// black-and-white one is clear (its size is `Width`, `Height`, `Scale`).
    Brightness,
    Contrast,
    Fade,
    Transparency,
}
