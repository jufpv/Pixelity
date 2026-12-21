//! Bornes exactes des tracés : les poignées lisses élargissent le cadre.

use pixelity_core::{PathNode, Rect, Subpath, Vec2, VectorPath};

#[test]
fn bounds_inclut_les_extrema_des_courbes_de_bezier() {
    // Deux ancres à y=0 avec des poignées vers -40 : la courbe culmine à -30
    // alors que les ancres seules resteraient sur y=0.
    let path = VectorPath {
        subpaths: vec![Subpath {
            nodes: vec![
                PathNode {
                    point: Vec2::new(0.0, 0.0),
                    in_handle: None,
                    out_handle: Some(Vec2::new(0.0, -40.0)),
                    smooth: true,
                },
                PathNode {
                    point: Vec2::new(100.0, 0.0),
                    in_handle: Some(Vec2::new(0.0, -40.0)),
                    out_handle: None,
                    smooth: true,
                },
            ],
            closed: false,
        }],
    };
    assert_eq!(path.bounds(), Rect::new(0, -30, 100, 30));
}

#[test]
fn bounds_inclut_les_extrema_sur_segment_de_fermeture() {
    let path = VectorPath {
        subpaths: vec![Subpath {
            nodes: vec![
                PathNode {
                    point: Vec2::new(0.0, 0.0),
                    in_handle: Some(Vec2::new(0.0, -30.0)),
                    out_handle: None,
                    smooth: true,
                },
                PathNode::corner(Vec2::new(20.0, 0.0)),
                PathNode::corner(Vec2::new(10.0, 20.0)),
            ],
            closed: true,
        }],
    };
    // Segment de fermeture du dernier nœud vers le premier : la poignée
    // entrante du premier tire la courbe au-dessus de y=0.
    assert!(path.bounds().y < 0, "bounds={:?}", path.bounds());
    assert!(path.bounds().x <= 0);
    assert!(path.bounds().right() >= 20);
    assert!(path.bounds().bottom() >= 20);
}
