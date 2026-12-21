//! A family's intelligence, read through the generic objects: parameters with their formulas,
//! types, forms, reference planes, labelled dimensions, locked alignments, nested families and
//! what drives what.
//!
//! Formula codes were derived by recomputing 2 534 formulas of 256 families from the values stored
//! per family type; `rounddown` (20) from two more families. Functions 8 and 14 stay unknown (14
//! gives a positive argument back unchanged); `>` and `<` could also be `>=` and `<=` as far as the
//! numbers tell.
//!
//! Files before about 2021 store a unit type number instead of a spec. Unit type 0 is a length:
//! it is on length parameters, and constants with it are round numbers in millimetres. Unit type 3
//! is an angle: it is on an angle parameter whose value is a quarter turn in radians, and on the
//! constant 1.5707963268 that the parameter is subtracted from.

use std::collections::HashMap;

use rvt_model::{
    Curve, DrivenDimension, DrivenDimensionTerm, DrivenValue, DrivenValueTerm, FamilyAlignment, FamilyDefinition, FamilyDimension, FamilyDimensionSegment, FamilyLink, FamilyParameter,
    FamilyReferencePlane, FamilySketch, FamilySolid, FamilyTypeDefinition, FamilyTypeValue, FamilyValue, FieldValue, FieldView, NestedFamily, ObjectView,
};

use crate::objects::ObjectStore;
use crate::Document;

const P_EXTRUSION_START: i64 = -1001800;
const P_EXTRUSION_END: i64 = -1001801;
const P_REVOLUTION_START: i64 = -1001802;
const P_REVOLUTION_END: i64 = -1001803;
const P_VISIBLE: i64 = -1006205;
/// Segment flag of an equality constraint: in 90 dimensions of 93 families every segment that has
/// it is as long as the others of its dimension, and no segment of those dimensions lacks it.
const SEGMENT_EQUAL: i64 = 2;

/// Names of the built-in parameters this reader meets on forms and in family types.
fn builtin_name(id: i64) -> Option<&'static str> {
    Some(match id {
        P_EXTRUSION_START => "Extrusion Start",
        P_EXTRUSION_END => "Extrusion End",
        P_REVOLUTION_START => "Start Angle",
        P_REVOLUTION_END => "End Angle",
        P_VISIBLE => "Visible",
        -1002107 => "Material",
        -1010103 => "Type Comments",
        -1002500 => "Keynote",
        _ => return None,
    })
}

/// An object of a record: the root, an inline object or a pointer target.
#[derive(Clone, Copy)]
struct Node<'a> {
    view: &'a ObjectView,
    class: &'a str,
    fields: &'a [FieldView],
}

impl<'a> Node<'a> {
    fn root(view: &'a ObjectView) -> Self {
        Node { view, class: &view.class, fields: &view.fields }
    }
    fn of(view: &'a ObjectView, v: &'a FieldValue) -> Option<Self> {
        let o = match v {
            FieldValue::Object(o) => o,
            FieldValue::Ref { target } => view.objects.get(*target)?,
            _ => return None,
        };
        Some(Node { view, class: &o.class, fields: &o.fields })
    }
    fn get(&self, name: &str) -> Option<&'a FieldValue> {
        self.fields.iter().find(|f| f.name == name).map(|f| &f.value)
    }
    /// An inline object or the target of a pointer.
    fn sub(&self, name: &str) -> Option<Node<'a>> {
        Node::of(self.view, self.get(name)?)
    }
    fn items(&self, name: &str) -> Vec<Node<'a>> {
        self.get(name).and_then(|v| v.as_list()).unwrap_or(&[]).iter().filter_map(|v| Node::of(self.view, v)).collect()
    }
    fn int(&self, name: &str) -> Option<i64> {
        self.get(name)?.as_i64()
    }
    fn f64(&self, name: &str) -> Option<f64> {
        self.get(name)?.as_f64()
    }
    fn bool(&self, name: &str) -> Option<bool> {
        match self.get(name)? {
            FieldValue::Bool(b) => Some(*b),
            _ => None,
        }
    }
    fn str(&self, name: &str) -> Option<&'a str> {
        self.get(name)?.as_str()
    }
    fn id(&self, name: &str) -> Option<i64> {
        self.get(name)?.element()
    }
    fn f64s(&self, name: &str) -> Option<Vec<f64>> {
        self.get(name)?.as_list()?.iter().map(|v| v.as_f64()).collect()
    }
    fn xyz(&self, name: &str) -> Option<[f64; 3]> {
        let v = self.f64s(name)?;
        (v.len() == 3).then(|| [v[0], v[1], v[2]])
    }
    /// The text of a `ForgeTypeId` field; none when empty.
    fn forge(&self, name: &str) -> Option<String> {
        self.sub(name)?.str("m_typeId").filter(|t| !t.is_empty()).map(String::from)
    }
}

/// Prefix of a spec text made from the unit type number of an older file.
const UNIT_TYPE: &str = "unitType:";
const UNIT_TYPE_LENGTH: &str = "unitType:0";
const UNIT_TYPE_ANGLE: &str = "unitType:3";

/// A formula as stored (`m_oExpression`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Expr {
    Bin(i64, Box<Expr>, Box<Expr>),
    Un(i64, Box<Expr>),
    Fn(i64, Vec<Expr>),
    Param(i64),
    Paren(Box<Expr>),
    /// Value in internal units, with its spec.
    Num(f64, Option<String>),
    Str(String),
    Other(String),
}

fn parse(n: &Node) -> Expr {
    let sub = |f: &str| Box::new(n.sub(f).map_or(Expr::Other("?".into()), |x| parse(&x)));
    match n.class {
        "BinaryOperatorExpression" => Expr::Bin(n.int("m_binaryOperator").unwrap_or(-1), sub("m_pLeftSubexpression"), sub("m_pRightSubexpression")),
        "UnaryOperatorExpression" => Expr::Un(n.int("m_unaryOperator").unwrap_or(-1), sub("m_pSubexpression")),
        "ParenExpression" => Expr::Paren(sub("m_pSubexpression")),
        "FunctionExpression" => Expr::Fn(n.int("m_function").unwrap_or(-1), n.items("m_subexpressions").iter().map(parse).collect()),
        "ParameterExpression" | "CalculatedParameterExpression" => Expr::Param(n.id("m_paramId").unwrap_or(-1)),
        "NumberConstantExpression" => Expr::Num(n.f64("m_value").unwrap_or(0.0), n.forge("m_specTypeId").or_else(|| n.int("m_unitType").map(|u| format!("{UNIT_TYPE}{u}")))),
        "StringConstantExpression" => Expr::Str(n.str("m_value").unwrap_or_default().to_string()),
        "StringVariableExpression" => Expr::Other(n.str("m_str").unwrap_or_default().to_string()),
        other => Expr::Other(other.to_string()),
    }
}

/// A number without floating point noise.
pub(crate) fn number_text(v: f64) -> String {
    let t = format!("{v:.10}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" { "0".into() } else { t.to_string() }
}

/// Formula text; lengths in millimetres, angles in degrees. The file keeps the value, not the unit
/// the author typed, so a length typed in metres is written in millimetres here.
pub(crate) fn render(e: &Expr, name: &dyn Fn(i64) -> String) -> String {
    match e {
        Expr::Bin(op, a, b) => {
            let text = match op {
                1 => "+".to_string(),
                2 => "-".to_string(),
                3 => "*".to_string(),
                4 => "/".to_string(),
                5 => "^".to_string(),
                6 => "=".to_string(),
                7 => ">".to_string(),
                8 => "<".to_string(),
                o => format!("op{o}"),
            };
            format!("{} {text} {}", render(a, name), render(b, name))
        }
        Expr::Un(1, a) => format!("-{}", render(a, name)),
        Expr::Un(o, a) => format!("unary{o}({})", render(a, name)),
        Expr::Paren(a) => format!("({})", render(a, name)),
        Expr::Fn(f, args) => {
            let text = match f {
                1 => "sin".to_string(),
                2 => "cos".to_string(),
                3 => "tan".to_string(),
                6 => "atan".to_string(),
                9 => "sqrt".to_string(),
                10 => "if".to_string(),
                11 => "or".to_string(),
                12 => "and".to_string(),
                13 => "not".to_string(),
                16 => "pi".to_string(),
                19 => "roundup".to_string(),
                20 => "rounddown".to_string(),
                21 => "size_lookup".to_string(),
                o => format!("function{o}"),
            };
            format!("{text}({})", args.iter().map(|a| render(a, name)).collect::<Vec<_>>().join(", "))
        }
        Expr::Param(i) => name(*i),
        Expr::Num(v, spec) => match spec.as_deref() {
            Some(s) if s.contains(":length-") || s == UNIT_TYPE_LENGTH => format!("{} mm", number_text(v * 304.8)),
            Some(s) if s.contains(":angle-") || s == UNIT_TYPE_ANGLE => format!("{}°", number_text(v.to_degrees())),
            _ => number_text(*v),
        },
        Expr::Str(s) => format!("\"{s}\""),
        Expr::Other(s) => s.clone(),
    }
}

pub(crate) fn line_curve(origin: [f64; 3], dir: [f64; 3], ends: [f64; 2]) -> Curve {
    let at = |t: f64| std::array::from_fn(|i| origin[i] + t * dir[i]);
    Curve { kind: "line", p0: Some(at(ends[0])), p1: Some(at(ends[1])), ..Curve::default() }
}

/// A geometry curve object as a neutral curve; other curve classes keep only their kind.
fn curve_of(n: &Node) -> Curve {
    let ends = n.f64s("m_endParams").filter(|e| e.len() == 2);
    match n.class {
        "GLine" => match (n.xyz("m_origin"), n.xyz("m_dirVec"), &ends) {
            (Some(o), Some(d), Some(e)) => line_curve(o, d, [e[0], e[1]]),
            _ => Curve { kind: "line", ..Curve::default() },
        },
        "GArc" => Curve {
            kind: "arc",
            center: n.xyz("m_center"),
            x: n.xyz("m_xVec"),
            y: n.xyz("m_yVec"),
            r: n.f64("m_radius"),
            t0: ends.as_ref().map(|e| e[0]),
            t1: ends.as_ref().map(|e| e[1]),
            ..Curve::default()
        },
        _ => Curve { kind: "other", ..Curve::default() },
    }
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Cells of an element's cell list.
fn cells<'a>(n: &Node<'a>) -> Vec<Node<'a>> {
    n.sub("m_cellList").map_or(Vec::new(), |c| c.items("m_cells"))
}

/// The sketch an element belongs to.
fn sketch_of(n: &Node) -> Option<i64> {
    cells(n).iter().find(|c| c.class == "SketchMembership").and_then(|c| c.id("m_groupId")).filter(|s| *s > 0)
}

fn stored_number(n: &Node, id: i64) -> Option<f64> {
    n.sub("m_pParamValueSetDouble")?.items("m_paramSet").iter().find(|i| i.id("m_paramId") == Some(id))?.f64("m_value")
}

fn stored_int(n: &Node, id: i64) -> Option<i64> {
    n.sub("m_pParamValueSetInt")?.items("m_paramSet").iter().find(|i| i.id("m_paramId") == Some(id))?.int("m_value")
}

fn solid_kind(class: &str) -> &'static str {
    match class {
        "ExtrusionElem" => "extrusion",
        "BlendElem" => "blend",
        "RevolutionElem" => "revolve",
        "SweepElem" => "sweep",
        "SweptBlendElem" => "swept_blend",
        "FreeFormElement" => "free_form",
        "FormElem" => "form",
        _ => "other",
    }
}

fn dimension_kind(o: &ObjectView) -> &'static str {
    if o.is_a("LinearConstraint") {
        "linear"
    } else if o.is_a("RadialConstraint") {
        "radial"
    } else if o.class.contains("Angular") || o.parents.iter().any(|p| p.contains("Angular")) {
        "angular"
    } else {
        "other"
    }
}

/// The value of a `NamedParam`: only what is set.
fn value_of(p: &Node) -> FamilyValue {
    FamilyValue {
        number: p.f64("m_value").filter(|v| *v != 0.0),
        text: p.str("m_str").filter(|s| !s.is_empty()).map(String::from),
        element: p.id("m_elemId").filter(|e| *e != -1),
        integer: p.int("m_int").filter(|i| *i != 0),
    }
}

/// Elements a dimension's witnesses point at, in witness order.
fn witness_elements(r: &Node) -> Vec<i64> {
    r.items("m_witnessRefs").iter().filter_map(|w| w.sub("m_pWitnessRef")?.sub("m_geomRef")?.id("m_elemId")).collect()
}

/// The definition of the family whose elements `store` holds. `family`: its `Family` element;
/// none takes the one that no other family owns. `types_from` gives the family types when the
/// definition itself has none (a loaded family keeps its types in the project).
pub(crate) fn definition(store: &ObjectStore, family: Option<u64>, types_from: Option<&ObjectView>) -> Option<FamilyDefinition> {
    let families: Vec<ObjectView> = store.ids_of_class("Family").into_iter().filter_map(|id| store.view(id, None)).collect();
    let host = match family {
        Some(id) => families.iter().find(|f| f.id == id)?,
        None => families.iter().find(|f| f.get("m_famId").and_then(|v| v.element()) == Some(-1))?,
    };
    let n = Node::root(host);
    let family = host.id as i64;

    // parameter elements: caption, spec, group and shared GUID
    let mut names: HashMap<i64, String> = HashMap::new();
    let mut defs: HashMap<i64, (Option<String>, Option<String>, Option<String>, Option<i64>)> = HashMap::new();
    for id in store.ids_of_class("ParamElem") {
        let Some(view) = store.view(id, None) else { continue };
        let r = Node::root(&view);
        let Some(def) = r.sub("m_pParamDef") else { continue };
        if let Some(caption) = def.str("m_caption") {
            names.insert(id as i64, caption.to_string());
        }
        let guid = r.sub("m_externalParamKey").and_then(|k| k.sub("m_guidValue")).and_then(|g| g.str("m_guid").map(String::from));
        defs.insert(id as i64, (def.forge("m_specTypeId"), def.forge("m_groupTypeId"), guid, def.int("m_unitType")));
    }
    let name_of = |i: i64| names.get(&i).cloned().or_else(|| builtin_name(i).map(String::from)).unwrap_or_else(|| format!("parameter {i}"));

    let parameters: Vec<FamilyParameter> = n.sub("m_familyParams").map_or(Vec::new(), |q| {
        q.items("m_params")
            .iter()
            .filter_map(|item| {
                let pid = item.id("m_paramId")?;
                let def = defs.get(&pid);
                Some(FamilyParameter {
                    id: pid,
                    name: name_of(pid),
                    instance: item.bool("m_instance").unwrap_or(false),
                    reporting: item.bool("m_reporting").unwrap_or(false),
                    formula: item.sub("m_oExpression").map(|e| render(&parse(&e), &name_of)),
                    spec: def.and_then(|d| d.0.clone()),
                    unit_type: def.and_then(|d| d.3),
                    group: def.and_then(|d| d.1.clone()),
                    guid: def.and_then(|d| d.2.clone()),
                    value: value_of(item),
                })
            })
            .collect()
    });
    let read_types = |x: &Node| -> Vec<FamilyTypeDefinition> {
        x.sub("m_pFamilyTypes").map_or(Vec::new(), |t| {
            t.items("m_pairs")
                .iter()
                .map(|p| FamilyTypeDefinition {
                    name: p.str("name").unwrap_or_default().to_string(),
                    values: p.sub("params").map_or(Vec::new(), |q| {
                        q.items("m_params").iter().filter_map(|v| Some(FamilyTypeValue { parameter: v.id("m_paramId")?, name: name_of(v.id("m_paramId")?), value: value_of(v) })).collect()
                    }),
                })
                .collect()
        })
    };
    let mut types = read_types(&n);
    if types.is_empty() {
        types = types_from.map_or(Vec::new(), |t| read_types(&Node::root(t)));
    }

    let manager = n.sub("m_oFamDimConstrMgr");
    let driven = manager.map_or(Vec::new(), |m| {
        m.items("m_paramExprs")
            .iter()
            .filter_map(|pair| {
                let (key, expr) = (pair.sub("first")?, pair.sub("second")?);
                Some(DrivenValue {
                    element: key.id("m_elementId")?,
                    index: key.int("m_int64").unwrap_or(0),
                    terms: expr.items("m_entries").iter().filter_map(|t| Some(DrivenValueTerm { factor: t.f64("m_coef")?, parameter: t.id("m_paramId")?, name: name_of(t.id("m_paramId")?) })).collect(),
                })
            })
            .collect()
    });
    let driven_dimensions = manager.map_or(Vec::new(), |m| {
        m.items("m_drivenDimSegs")
            .iter()
            .filter_map(|pair| {
                let key = pair.sub("first")?;
                let expr = pair.sub("second")?.sub("m_oDimValueExpr")?;
                Some(DrivenDimension {
                    element: key.id("m_elementId")?,
                    index: key.int("m_int64").unwrap_or(0),
                    offset: expr.f64("m_offset").unwrap_or(0.0),
                    terms: expr.items("m_entries").iter().filter_map(|t| Some(DrivenDimensionTerm { factor: t.f64("m_coeff")?, dimension: t.id("m_dimId")?, segment: t.int("m_seg").unwrap_or(0) })).collect(),
                })
            })
            .collect()
    });

    let links = |x: &Node| -> Vec<FamilyLink> {
        cells(x)
            .iter()
            .flat_map(|c| c.items("m_paramDrivenData"))
            .filter_map(|p| {
                let (property, parameter) = (p.id("m_elemPropId")?, p.id("m_famParamId")?);
                Some(FamilyLink { property, property_name: name_of(property), parameter, parameter_name: name_of(parameter) })
            })
            .collect()
    };
    let owned = |class: &str| -> Vec<ObjectView> {
        store.ids_of_class(class).into_iter().filter_map(|id| store.view(id, None)).filter(|v| v.get("m_famId").and_then(|f| f.element()) == Some(family)).collect()
    };

    // sketch -> its curves, through the sketch membership of curve elements
    let mut sketch_curves: HashMap<i64, Vec<Curve>> = HashMap::new();
    for view in owned("CurveElem") {
        let r = Node::root(&view);
        let curve = r.sub("m_pCurveDriver").and_then(|d| d.sub("m_pCrv")).map(|c| Curve { id: view.id, ..curve_of(&c) });
        if let (Some(s), Some(c)) = (sketch_of(&r), curve) {
            sketch_curves.entry(s).or_default().push(c);
        }
    }

    let solids = owned("GenSweep")
        .iter()
        .map(|view| {
            let r = Node::root(view);
            let class = view.class.as_str();
            let mut sketches = Vec::new();
            sketches.extend(r.id("m_sketchId"));
            sketches.extend(r.id("m_pathSketchId"));
            let mut loops: Vec<Vec<Curve>> = Vec::new();
            for c in cells(&r) {
                sketches.extend(c.id("m_sketchId"));
                for l in c.items("m_pCurveLoops") {
                    loops.push(l.items("m_curves").iter().map(curve_of).collect());
                }
            }
            sketches.retain(|s| *s > 0);
            sketches.dedup();
            if loops.is_empty() {
                loops = sketches.iter().filter_map(|s| sketch_curves.get(s).cloned()).collect();
            }
            let (p_start, p_end) = if class == "RevolutionElem" { (P_REVOLUTION_START, P_REVOLUTION_END) } else { (P_EXTRUSION_START, P_EXTRUSION_END) };
            let end = stored_number(&r, p_end);
            FamilySolid {
                id: view.id,
                class: class.to_string(),
                kind: solid_kind(class),
                is_void: r.bool("m_cutting").unwrap_or(false),
                visible: stored_int(&r, P_VISIBLE).map(|v| v != 0),
                material: r.id("m_materialId").filter(|m| *m > 0),
                subcategory: r.id("m_categoryId").filter(|m| *m != -1),
                visibility_flags: r.sub("m_famElemVisibility").and_then(|v| v.int("m_flags")),
                start: stored_number(&r, p_start).or(end.map(|_| 0.0)),
                end,
                sketches,
                loops,
                links: links(&r),
            }
        })
        .collect();

    let reference_planes = owned("RefPlane")
        .iter()
        .filter_map(|view| {
            let r = Node::root(view);
            let p = r.sub("m_pSurface")?;
            Some(FamilyReferencePlane {
                id: view.id,
                name: r.str("m_text").unwrap_or_default().to_string(),
                origin: p.xyz("m_origin"),
                normal: p.xyz("m_xVec").zip(p.xyz("m_yVec")).map(|(a, b)| cross(a, b)),
                reference_kind: r.int("m_refName").unwrap_or(0),
                links: links(&r),
            })
        })
        .collect();

    let (mut dimensions, mut alignments) = (Vec::new(), Vec::new());
    for view in owned("Dimension") {
        let r = Node::root(&view);
        let view_id = r.id("m_ownerDBViewId").filter(|v| *v != -1);
        if view.class == "Alignment" {
            alignments.push(FamilyAlignment { id: view.id, view: view_id, sketch: sketch_of(&r), references: witness_elements(&r), direction: r.xyz("m_constrDir") });
            continue;
        }
        let segments = r
            .items("m_ArrSegInfo")
            .iter()
            .map(|s| {
                let label = s.id("m_paramId").filter(|l| *l != -1);
                let value = s.items("m_values").first().and_then(|v| v.f64("m_value"));
                FamilyDimensionSegment { value: value.or(s.f64("m_lockedValue")), label, label_name: label.map(&name_of), equal: s.int("m_flags").unwrap_or(0) & SEGMENT_EQUAL != 0, flags: s.int("m_flags").unwrap_or(0) }
            })
            .collect();
        dimensions.push(FamilyDimension {
            id: view.id,
            class: view.class.clone(),
            kind: dimension_kind(&view),
            view: view_id,
            sketch: sketch_of(&r),
            references: witness_elements(&r),
            segments,
            flags: r.int("m_flags").unwrap_or(0),
        });
    }

    let mut sketches: Vec<FamilySketch> = sketch_curves.into_iter().map(|(id, curves)| FamilySketch { id, curves }).collect();
    sketches.sort_by_key(|s| s.id);

    let symbols: HashMap<i64, (String, Option<i64>)> = store
        .ids_of_class("Symbol")
        .into_iter()
        .filter_map(|id| store.view(id, None))
        .map(|v| {
            let r = Node::root(&v);
            (v.id as i64, (r.sub("m_symbolInfo").and_then(|s| s.str("m_name").map(String::from)).unwrap_or_default(), r.id("m_familyId")))
        })
        .collect();
    let family_names: HashMap<i64, String> = families.iter().filter_map(|f| Some((f.id as i64, f.get("m_name")?.as_str()?.to_string()))).collect();
    let nested = owned("FamilyInstance")
        .iter()
        .map(|view| {
            let r = Node::root(view);
            let symbol = r.id("m_masterSymbolId").unwrap_or(-1);
            let info = symbols.get(&symbol);
            NestedFamily {
                id: view.id,
                symbol,
                type_name: info.map(|i| i.0.clone()),
                family: info.and_then(|i| i.1),
                family_name: info.and_then(|i| i.1).and_then(|f| family_names.get(&f).cloned()),
                links: links(&r),
            }
        })
        .collect();

    Some(FamilyDefinition {
        id: host.id,
        name: n.str("m_name").unwrap_or_default().to_string(),
        category: n.id("m_categoryId").unwrap_or(-1),
        parameters,
        types,
        solids,
        reference_planes,
        sketches,
        dimensions,
        alignments,
        nested,
        driven,
        driven_dimensions,
    })
}

impl Document {
    /// A family's definition: parameters with formulas, types, forms, reference planes and
    /// constraints. Without `family`: the family this file defines (a `.rfa`). With `family`: a
    /// family loaded in this project, read from its own document; its types come from the
    /// project's `Family` element. None when the file has no object records for it.
    pub fn family_definition(&self, family: Option<u64>) -> Option<FamilyDefinition> {
        match family {
            None => definition(self.object_store()?, None, None),
            Some(id) => {
                let project = self.object(id);
                match self.family_object_store(id) {
                    Some(store) => definition(&store, None, project.as_ref()).map(|d| FamilyDefinition { id, name: project.as_ref().and_then(|p| p.get("m_name")?.as_str().map(String::from)).unwrap_or(d.name.clone()), ..d }),
                    None => definition(self.object_store()?, Some(id), None),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(id: i64) -> String {
        match id {
            1 => "diameter".into(),
            2 => "Rechts".into(),
            _ => format!("p{id}"),
        }
    }

    fn num(v: f64) -> Expr {
        Expr::Num(v, None)
    }

    fn p(i: i64) -> Expr {
        Expr::Param(i)
    }

    #[test]
    fn binary_operators_keep_order_and_spaces() {
        let e = Expr::Bin(3, Box::new(p(1)), Box::new(num(0.5)));
        assert_eq!(render(&e, &names), "diameter * 0.5");
        for (code, text) in [(1, "+"), (2, "-"), (4, "/"), (5, "^"), (6, "="), (7, ">"), (8, "<")] {
            let e = Expr::Bin(code, Box::new(p(1)), Box::new(p(2)));
            assert_eq!(render(&e, &names), format!("diameter {text} Rechts"));
        }
    }

    #[test]
    fn stored_parentheses_and_unary_minus_are_written() {
        let e = Expr::Bin(3, Box::new(Expr::Paren(Box::new(Expr::Bin(1, Box::new(p(1)), Box::new(num(2.0)))))), Box::new(Expr::Un(1, Box::new(p(2)))));
        assert_eq!(render(&e, &names), "(diameter + 2) * -Rechts");
    }

    #[test]
    fn functions_have_their_names_and_arguments() {
        let e = Expr::Fn(10, vec![Expr::Bin(7, Box::new(p(1)), Box::new(num(1.0))), p(2), Expr::Fn(13, vec![p(2)])]);
        assert_eq!(render(&e, &names), "if(diameter > 1, Rechts, not(Rechts))");
        assert_eq!(render(&Expr::Fn(16, vec![]), &names), "pi()");
        assert_eq!(render(&Expr::Fn(20, vec![p(1)]), &names), "rounddown(diameter)");
        assert_eq!(render(&Expr::Fn(12, vec![p(1), p(2)]), &names), "and(diameter, Rechts)");
        assert_eq!(render(&Expr::Fn(11, vec![p(1), p(2)]), &names), "or(diameter, Rechts)");
    }

    #[test]
    fn unknown_codes_stay_visible() {
        assert_eq!(render(&Expr::Fn(8, vec![p(1)]), &names), "function8(diameter)");
        assert_eq!(render(&Expr::Fn(14, vec![p(1)]), &names), "function14(diameter)");
        let e = Expr::Bin(99, Box::new(p(1)), Box::new(p(2)));
        assert_eq!(render(&e, &names), "diameter op99 Rechts");
    }

    #[test]
    fn size_lookup_writes_its_table_column_as_text() {
        let e = Expr::Fn(21, vec![p(1), Expr::Str("kolom A".into()), num(0.0), p(2)]);
        assert_eq!(render(&e, &names), "size_lookup(diameter, \"kolom A\", 0, Rechts)");
    }

    #[test]
    fn constants_with_a_unit_are_written_in_that_unit() {
        let len = Expr::Num(0.32808398950131235, Some("autodesk.spec.aec:length-2.0.0".into()));
        assert_eq!(render(&len, &names), "100 mm");
        let ang = Expr::Num(std::f64::consts::FRAC_PI_2, Some("autodesk.spec.aec:angle-2.0.0".into()));
        assert_eq!(render(&ang, &names), "90°");
        let plain = Expr::Num(0.5, Some("autodesk.spec.aec:number-2.0.0".into()));
        assert_eq!(render(&plain, &names), "0.5");
        let old = Expr::Num(0.03280839895013123, Some("unitType:0".into()));
        assert_eq!(render(&old, &names), "10 mm");
        assert_eq!(render(&Expr::Num(std::f64::consts::FRAC_PI_2, Some("unitType:3".into())), &names), "90°");
        assert_eq!(render(&Expr::Num(2.0, Some("unitType:4".into())), &names), "2");
    }

    #[test]
    fn number_text_drops_float_noise() {
        assert_eq!(number_text(0.30000000000000004), "0.3");
        assert_eq!(number_text(1250.0), "1250");
    }

    #[test]
    fn line_ends_follow_from_origin_direction_and_parameters() {
        let c = line_curve([1.0, 2.0, 0.0], [1.0, 0.0, 0.0], [-1.0, 3.0]);
        assert_eq!(c.kind, "line");
        assert_eq!(c.p0, Some([0.0, 2.0, 0.0]));
        assert_eq!(c.p1, Some([4.0, 2.0, 0.0]));
    }
}
