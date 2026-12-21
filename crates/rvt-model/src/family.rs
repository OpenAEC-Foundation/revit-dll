//! A family's own definition: parameters with their formulas, types, forms, reference planes and
//! the constraints that tie them together (labelled dimensions, locked alignments, driven values).
//! Lengths are in feet and angles in radians, except in formula text.

use serde::Serialize;

use crate::Curve;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FamilyDefinition {
    pub id: u64,
    pub name: String,
    pub category: i64,
    pub parameters: Vec<FamilyParameter>,
    pub types: Vec<FamilyTypeDefinition>,
    pub solids: Vec<FamilySolid>,
    pub reference_planes: Vec<FamilyReferencePlane>,
    /// Sketches with their curves: the profile of a profile family, the loops and paths of forms.
    pub sketches: Vec<FamilySketch>,
    /// Dimensions, with the parameter that labels each segment.
    pub dimensions: Vec<FamilyDimension>,
    /// Locked alignments: two references held in one plane.
    pub alignments: Vec<FamilyAlignment>,
    pub nested: Vec<NestedFamily>,
    /// Values of elements that follow from parameters.
    pub driven: Vec<DrivenValue>,
    /// Dimension segments that follow from other dimension segments.
    pub driven_dimensions: Vec<DrivenDimension>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FamilyParameter {
    pub id: i64,
    pub name: String,
    pub instance: bool,
    pub reporting: bool,
    /// Formula text; lengths in millimetres, angles in degrees.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spec: Option<String>,
    /// Unit type number of files before about 2021, which have no spec; 0 = length, 3 = angle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_type: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Shared parameter GUID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guid: Option<String>,
    /// The value in the file's current type.
    pub value: FamilyValue,
}

/// A stored parameter value. The file keeps a number, a text, an element and an integer for each
/// value; the parameter's spec says which one counts. Only the ones that are set are written.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct FamilyValue {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integer: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FamilyTypeDefinition {
    pub name: String,
    pub values: Vec<FamilyTypeValue>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FamilyTypeValue {
    pub parameter: i64,
    pub name: String,
    #[serde(flatten)]
    pub value: FamilyValue,
}

/// A solid or void form.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FamilySolid {
    pub id: u64,
    pub class: String,
    /// "extrusion", "blend", "revolve", "sweep", "swept_blend", "free_form", "form" or "other".
    pub kind: &'static str,
    pub is_void: bool,
    pub visible: Option<bool>,
    pub material: Option<i64>,
    pub subcategory: Option<i64>,
    /// Bits per detail level and view direction, as stored.
    pub visibility_flags: Option<i64>,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub sketches: Vec<i64>,
    /// Profile loops, where the form stores them.
    pub loops: Vec<Vec<Curve>>,
    pub links: Vec<FamilyLink>,
}

/// An element property driven by a family parameter.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FamilyLink {
    pub property: i64,
    pub property_name: String,
    pub parameter: i64,
    pub parameter_name: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FamilySketch {
    pub id: i64,
    /// The curves of the sketch, each with the id of its curve element.
    pub curves: Vec<Curve>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FamilyReferencePlane {
    pub id: u64,
    pub name: String,
    pub origin: Option<[f64; 3]>,
    pub normal: Option<[f64; 3]>,
    /// The "Is Reference" setting, as stored.
    pub reference_kind: i64,
    pub links: Vec<FamilyLink>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FamilyDimension {
    pub id: u64,
    pub class: String,
    /// "linear", "angular", "radial" or "other".
    pub kind: &'static str,
    pub view: Option<i64>,
    /// The sketch the dimension belongs to.
    pub sketch: Option<i64>,
    /// The elements the dimension measures between, in witness order.
    pub references: Vec<i64>,
    pub segments: Vec<FamilyDimensionSegment>,
    /// Flags of the dimension, as stored.
    pub flags: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FamilyDimensionSegment {
    pub value: Option<f64>,
    /// The parameter that labels the segment.
    pub label: Option<i64>,
    pub label_name: Option<String>,
    /// The segment is held as long as the other equal segments of its dimension.
    pub equal: bool,
    /// Flags of the segment, as stored.
    pub flags: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FamilyAlignment {
    pub id: u64,
    pub view: Option<i64>,
    pub sketch: Option<i64>,
    /// The two elements held together.
    pub references: Vec<i64>,
    /// Direction across which the references are held.
    pub direction: Option<[f64; 3]>,
}

/// A family placed inside a family.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct NestedFamily {
    pub id: u64,
    pub symbol: i64,
    pub type_name: Option<String>,
    pub family: Option<i64>,
    pub family_name: Option<String>,
    pub links: Vec<FamilyLink>,
}

/// A value of an element that follows from parameters: the sum of factor x parameter.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DrivenValue {
    pub element: i64,
    pub index: i64,
    pub terms: Vec<DrivenValueTerm>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DrivenValueTerm {
    pub factor: f64,
    pub parameter: i64,
    pub name: String,
}

/// A value of an element that follows from dimensions: offset + the sum of factor x segment.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DrivenDimension {
    pub element: i64,
    pub index: i64,
    pub offset: f64,
    pub terms: Vec<DrivenDimensionTerm>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DrivenDimensionTerm {
    pub factor: f64,
    pub dimension: i64,
    pub segment: i64,
}
