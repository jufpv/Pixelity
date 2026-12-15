//! Conversions entre le domaine (`imagin-core` / `imagin-app`) et les DTO.
//!
//! Le mapping est volontairement exhaustif et sans effet de bord : il est testé
//! champ par champ dans ce module.

use imagin_app::ports::Frame;
use imagin_app::{
    ControlChoice, ControlEntry, ControlNumber, CropInfo, PointF, Preferences, SelectionInfo,
    SessionError, SessionEvent, SessionSnapshot,
};
use imagin_core::{
    AdjustmentInfo, Affine, AppliedAdjustment, ControlValue, Document, ExportResult,
    ExportSettings, Histogram, HistoryEntry, Layer, LayerKind, NewDocumentSpec, Preview,
    RecentDocument, Rect, Viewport,
};

use super::dto::{
    AdjustmentInfoDto, AppliedAdjustmentDto, ControlChoiceDto, ControlEntryDto, ControlNumberDto,
    CropInfoDto, DocumentDto, EventKindDto, ExportFileDto, ExportResultDto, ExportSettingsDto,
    FrameDto, HistogramDto, HistoryEntryDto, ImaginError, LayerDto, LayerKindDto,
    NewDocumentSpecDto, PointDto, PreferencesDto, PreviewDto, RecentDocumentDto, RectDto,
    SelectionInfoDto, SessionEventDto, SessionSnapshotDto, TransformDto, ViewportRequestDto,
};

impl From<LayerKind> for LayerKindDto {
    fn from(kind: LayerKind) -> Self {
        match kind {
            LayerKind::Raster => Self::Raster,
            LayerKind::Group => Self::Group,
            LayerKind::Text => Self::Text,
            LayerKind::Vector => Self::Vector,
            LayerKind::Adjustment => Self::Adjustment,
        }
    }
}

impl From<LayerKindDto> for LayerKind {
    fn from(kind: LayerKindDto) -> Self {
        match kind {
            LayerKindDto::Raster => Self::Raster,
            LayerKindDto::Group => Self::Group,
            LayerKindDto::Text => Self::Text,
            LayerKindDto::Vector => Self::Vector,
            LayerKindDto::Adjustment => Self::Adjustment,
        }
    }
}

impl From<imagin_app::EventKind> for EventKindDto {
    fn from(kind: imagin_app::EventKind) -> Self {
        use imagin_app::EventKind as K;
        match kind {
            K::Document => Self::Document,
            K::Layers => Self::Layers,
            K::History => Self::History,
            K::View => Self::View,
            K::Tool => Self::Tool,
            K::Preferences => Self::Preferences,
            K::Controls => Self::Controls,
            K::Adjustments => Self::Adjustments,
            K::Content => Self::Content,
            K::Selection => Self::Selection,
        }
    }
}

impl From<Affine> for TransformDto {
    fn from(affine: Affine) -> Self {
        Self {
            a: affine.a,
            b: affine.b,
            c: affine.c,
            d: affine.d,
            e: affine.e,
            f: affine.f,
        }
    }
}

impl From<TransformDto> for Affine {
    fn from(transform: TransformDto) -> Self {
        Self {
            a: transform.a,
            b: transform.b,
            c: transform.c,
            d: transform.d,
            e: transform.e,
            f: transform.f,
        }
    }
}

impl From<PointDto> for PointF {
    fn from(point: PointDto) -> Self {
        Self {
            x: point.x,
            y: point.y,
        }
    }
}

impl From<SelectionInfo> for SelectionInfoDto {
    fn from(selection: SelectionInfo) -> Self {
        Self {
            bounds: selection.bounds.into(),
            coverage: selection.coverage,
        }
    }
}

impl From<CropInfo> for CropInfoDto {
    fn from(crop: CropInfo) -> Self {
        Self {
            x: crop.x,
            y: crop.y,
            width: crop.width,
            height: crop.height,
            angle_degrees: crop.angle_degrees,
        }
    }
}

impl From<Document> for DocumentDto {
    fn from(document: Document) -> Self {
        Self {
            name: document.name,
            width: document.width,
            height: document.height,
            resolution: document.resolution,
            color_space: document.color_space,
            bit_depth: document.bit_depth,
            dirty: document.dirty,
            seed: document.seed,
        }
    }
}

impl From<Layer> for LayerDto {
    fn from(layer: Layer) -> Self {
        Self {
            id: layer.id,
            name: layer.name,
            kind: layer.kind.into(),
            opacity: layer.opacity,
            blend: layer.blend,
            visible: layer.visible,
            locked: layer.locked,
            has_mask: layer.has_mask,
            depth: layer.depth,
            subtitle: layer.subtitle,
            expanded: layer.expanded,
            transform: layer.transform.into(),
        }
    }
}

impl From<RecentDocument> for RecentDocumentDto {
    fn from(recent: RecentDocument) -> Self {
        Self {
            name: recent.name,
            size: recent.size,
            age: recent.age,
            seed: recent.seed,
        }
    }
}

impl From<RecentDocumentDto> for RecentDocument {
    fn from(recent: RecentDocumentDto) -> Self {
        Self::new(recent.name, recent.size, recent.age, recent.seed)
    }
}

impl From<HistoryEntry> for HistoryEntryDto {
    fn from(entry: HistoryEntry) -> Self {
        Self {
            label: entry.label,
            icon: entry.icon,
        }
    }
}

impl From<AdjustmentInfo> for AdjustmentInfoDto {
    fn from(info: AdjustmentInfo) -> Self {
        Self {
            id: info.id,
            name: info.name,
            category: info.category,
            summary: info.summary,
        }
    }
}

impl From<AdjustmentInfoDto> for AdjustmentInfo {
    fn from(info: AdjustmentInfoDto) -> Self {
        Self::new(info.id, info.name, info.category, info.summary)
    }
}

impl From<AppliedAdjustment> for AppliedAdjustmentDto {
    fn from(applied: AppliedAdjustment) -> Self {
        Self {
            instance_id: applied.instance_id,
            info: applied.info.into(),
            enabled: applied.enabled,
        }
    }
}

impl From<Preview> for PreviewDto {
    fn from(preview: Preview) -> Self {
        Self {
            exposure: preview.exposure,
            contrast: preview.contrast,
            saturation: preview.saturation,
            temperature: preview.temperature,
        }
    }
}

impl From<Preferences> for PreferencesDto {
    fn from(preferences: Preferences) -> Self {
        Self {
            autosave: preferences.autosave,
            autosave_seconds: preferences.autosave_seconds,
            language: preferences.language,
            theme_name: preferences.theme_name,
            interpolation: preferences.interpolation,
            brush_cursor: preferences.brush_cursor,
            tool_rail_side: preferences.tool_rail_side,
            compact_panels: preferences.compact_panels,
        }
    }
}

impl From<ControlNumberDto> for ControlNumber {
    fn from(number: ControlNumberDto) -> Self {
        Self {
            control_id: number.control_id,
            value: number.value,
        }
    }
}

impl From<ControlChoiceDto> for ControlChoice {
    fn from(choice: ControlChoiceDto) -> Self {
        Self {
            control_id: choice.control_id,
            value: choice.value,
        }
    }
}

impl From<Histogram> for HistogramDto {
    fn from(histogram: Histogram) -> Self {
        Self {
            red: histogram.red.to_vec(),
            green: histogram.green.to_vec(),
            blue: histogram.blue.to_vec(),
            luma: histogram.luma.to_vec(),
        }
    }
}

impl From<ControlEntry> for ControlEntryDto {
    fn from(entry: ControlEntry) -> Self {
        let (number, choice) = match entry.value {
            ControlValue::Number(value) => (Some(value), None),
            ControlValue::Choice(value) => (None, Some(value)),
        };
        Self {
            owner_id: entry.owner_id,
            control_id: entry.control_id,
            number,
            choice,
        }
    }
}

impl From<SessionSnapshot> for SessionSnapshotDto {
    fn from(snapshot: SessionSnapshot) -> Self {
        Self {
            generation: snapshot.generation,
            document: snapshot.document.map(Into::into),
            layers: snapshot.layers.into_iter().map(Into::into).collect(),
            selected_layer: snapshot.selected_layer,
            recents: snapshot.recents.into_iter().map(Into::into).collect(),
            active_tool: snapshot.active_tool,
            show_rulers: snapshot.show_rulers,
            show_grid: snapshot.show_grid,
            show_guides: snapshot.show_guides,
            snap_enabled: snapshot.snap_enabled,
            workspace: snapshot.workspace,
            applied_adjustments: snapshot
                .applied_adjustments
                .into_iter()
                .map(Into::into)
                .collect(),
            history: snapshot.history.into_iter().map(Into::into).collect(),
            history_index: snapshot.history_index,
            can_undo: snapshot.can_undo,
            can_redo: snapshot.can_redo,
            preview: snapshot.preview.into(),
            preferences: snapshot.preferences.into(),
            undo_depth: snapshot.undo_depth,
            controls: snapshot.controls.into_iter().map(Into::into).collect(),
            render_revision: snapshot.render_revision,
            foreground_color: snapshot.foreground_color,
            selection: snapshot.selection.map(Into::into),
            crop: snapshot.crop.map(Into::into),
            preview_bypass: snapshot.preview_bypass,
        }
    }
}

impl From<SessionEvent> for SessionEventDto {
    fn from(event: SessionEvent) -> Self {
        Self {
            generation: event.generation,
            kind: event.kind.into(),
            snapshot: event.snapshot.into(),
        }
    }
}

impl From<SessionError> for ImaginError {
    fn from(error: SessionError) -> Self {
        Self {
            code: error.code,
            message: error.message,
            detail: error.detail,
        }
    }
}

impl From<NewDocumentSpecDto> for NewDocumentSpec {
    fn from(spec: NewDocumentSpecDto) -> Self {
        Self {
            name: spec.name,
            width: spec.width,
            height: spec.height,
            resolution: spec.resolution,
            color_space: spec.color_space,
            bit_depth: spec.bit_depth,
            background: spec.background,
        }
    }
}

impl From<ExportSettingsDto> for ExportSettings {
    fn from(settings: ExportSettingsDto) -> Self {
        Self {
            format: settings.format,
            quality: settings.quality,
            scale: settings.scale,
            profile: settings.profile,
            keep_metadata: settings.keep_metadata,
            transparent: settings.transparent,
        }
    }
}

impl From<ExportResult> for ExportResultDto {
    fn from(result: ExportResult) -> Self {
        Self {
            message: result.message,
            width: result.width,
            height: result.height,
        }
    }
}

impl From<ExportFileDto> for ExportResultDto {
    fn from(file: ExportFileDto) -> Self {
        Self {
            message: file.message,
            width: file.width,
            height: file.height,
        }
    }
}

impl From<imagin_io::IoError> for ImaginError {
    fn from(error: imagin_io::IoError) -> Self {
        Self {
            code: error.code,
            message: error.message,
            detail: None,
        }
    }
}

impl From<imagin_color::ColorError> for ImaginError {
    fn from(error: imagin_color::ColorError) -> Self {
        Self {
            code: error.code().to_string(),
            message: error.message,
            detail: None,
        }
    }
}

impl From<Rect> for RectDto {
    fn from(rect: Rect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

impl From<RectDto> for Rect {
    fn from(rect: RectDto) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

impl From<ViewportRequestDto> for Viewport {
    fn from(request: ViewportRequestDto) -> Self {
        Self {
            x: request.x,
            y: request.y,
            width: request.width,
            height: request.height,
            out_width: request.out_width,
            out_height: request.out_height,
        }
    }
}

impl From<Frame> for FrameDto {
    /// Convertit une frame du port de rendu.
    ///
    /// `generation` n'appartient pas à la frame : elle est renseignée par le
    /// pont (`SessionHandle::request_viewport`) à partir de l'instantané de
    /// session. La conversion la laisse donc à zéro.
    fn from(frame: Frame) -> Self {
        Self {
            width: frame.width,
            height: frame.height,
            pixels: frame.pixels,
            revision: frame.revision,
            generation: 0,
            dirty: frame.dirty.into_iter().map(Into::into).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use imagin_app::SessionState;

    #[test]
    fn nature_de_calque_va_et_vient() {
        for kind in [
            LayerKind::Raster,
            LayerKind::Group,
            LayerKind::Text,
            LayerKind::Vector,
            LayerKind::Adjustment,
        ] {
            let dto: LayerKindDto = kind.into();
            assert_eq!(LayerKind::from(dto), kind);
        }
    }

    #[test]
    fn nature_evenement_est_exhaustive() {
        use imagin_app::EventKind as K;
        let cases = [
            (K::Document, EventKindDto::Document),
            (K::Layers, EventKindDto::Layers),
            (K::History, EventKindDto::History),
            (K::View, EventKindDto::View),
            (K::Tool, EventKindDto::Tool),
            (K::Preferences, EventKindDto::Preferences),
            (K::Controls, EventKindDto::Controls),
            (K::Adjustments, EventKindDto::Adjustments),
            (K::Content, EventKindDto::Content),
            (K::Selection, EventKindDto::Selection),
        ];
        for (kind, expected) in cases {
            assert_eq!(EventKindDto::from(kind), expected);
        }
    }

    #[test]
    fn instantane_seed_est_complet() {
        let snapshot: SessionSnapshotDto = SessionState::seeded().snapshot().into();
        assert_eq!(snapshot.generation, 0);
        let document = snapshot.document.expect("document");
        assert_eq!(document.name, "Painted Hills");
        assert_eq!((document.width, document.height), (5472, 2736));
        assert_eq!(snapshot.layers.len(), 5);
        assert_eq!(snapshot.layers[0].kind, LayerKindDto::Text);
        assert!(snapshot.layers[4].has_mask);
        assert_eq!(snapshot.layers[3].kind, LayerKindDto::Adjustment);
        assert!((snapshot.layers[3].opacity - 0.85).abs() < f32::EPSILON);
        assert_eq!(snapshot.history.len(), 5);
        assert_eq!(snapshot.history[0].icon, "folder_open");
        assert_eq!(snapshot.history_index, 4);
        assert_eq!(snapshot.applied_adjustments.len(), 1);
        assert_eq!(snapshot.applied_adjustments[0].info.id, "colorBalance");
        assert_eq!(snapshot.recents.len(), 4);
        assert_eq!(snapshot.active_tool, "brush");
        assert_eq!(snapshot.workspace, "Édition photo");
        assert_eq!(snapshot.preferences.language, "Français");
        assert!(snapshot.controls.is_empty());
    }

    #[test]
    fn controles_numeriques_et_choix() {
        let mut state = SessionState::seeded();
        state
            .apply(imagin_app::SessionCommand::SetNumber {
                owner_id: "adj:adj-1".into(),
                control_id: "exposure".into(),
                value: 0.5,
            })
            .unwrap();
        state
            .apply(imagin_app::SessionCommand::SetChoice {
                owner_id: "adj:adj-1".into(),
                control_id: "mode".into(),
                value: "Doux".into(),
            })
            .unwrap();
        let snapshot: SessionSnapshotDto = state.snapshot().into();
        assert_eq!(snapshot.controls.len(), 2);
        let number = snapshot
            .controls
            .iter()
            .find(|entry| entry.control_id == "exposure")
            .expect("exposure");
        assert_eq!(number.number, Some(0.5));
        assert_eq!(number.choice, None);
        let choice = snapshot
            .controls
            .iter()
            .find(|entry| entry.control_id == "mode")
            .expect("mode");
        assert_eq!(choice.choice.as_deref(), Some("Doux"));
        assert_eq!(choice.number, None);
        assert!((snapshot.preview.exposure - 0.5).abs() < 1e-9);
    }

    #[test]
    fn controles_et_histogramme_vers_dto() {
        let number: ControlNumber = ControlNumberDto {
            control_id: "exposure".into(),
            value: 0.75,
        }
        .into();
        assert_eq!(number.control_id, "exposure");
        assert_eq!(number.value, 0.75);
        let choice: ControlChoice = ControlChoiceDto {
            control_id: "mode".into(),
            value: "Doux".into(),
        }
        .into();
        assert_eq!(choice.control_id, "mode");
        assert_eq!(choice.value, "Doux");

        let histogram = Histogram {
            red: core::array::from_fn(|index| index as u32),
            green: [0; 256],
            blue: [0; 256],
            luma: [0; 256],
        };
        let dto: HistogramDto = histogram.into();
        assert_eq!(dto.red.len(), 256);
        assert_eq!(dto.red[255], 255);
        assert_eq!(dto.green.len(), 256);
        assert_eq!(dto.blue.len(), 256);
        assert_eq!(dto.luma.len(), 256);

        let snapshot: SessionSnapshotDto = SessionState::seeded().snapshot().into();
        assert!(!snapshot.preview_bypass);
    }

    #[test]
    fn erreur_typee_conserve_le_code() {
        let error: ImaginError = SessionError::new("no_document", "Aucun document.").into();
        assert_eq!(error.code, "no_document");
        assert_eq!(error.message, "Aucun document.");
        assert_eq!(error.detail, None);
    }

    #[test]
    fn rectangle_va_et_vient() {
        let rect = Rect::new(3, -4, 12, 8);
        let dto: RectDto = rect.into();
        assert_eq!((dto.x, dto.y, dto.width, dto.height), (3, -4, 12, 8));
        assert_eq!(Rect::from(dto), rect);
    }

    #[test]
    fn viewport_demande_devient_fenetre() {
        let dto = ViewportRequestDto {
            x: 10.5,
            y: 20.25,
            width: 512.0,
            height: 256.0,
            out_width: 32,
            out_height: 16,
        };
        let viewport: Viewport = dto.into();
        assert_eq!(viewport.x, 10.5);
        assert_eq!(viewport.y, 20.25);
        assert_eq!(viewport.width, 512.0);
        assert_eq!(viewport.height, 256.0);
        assert_eq!(viewport.output_size(), (32, 16));
    }

    #[test]
    fn frame_conserve_pixels_et_zones_sales() {
        let frame = Frame {
            width: 2,
            height: 1,
            pixels: vec![1, 2, 3, 4, 5, 6, 7, 8],
            revision: 42,
            dirty: vec![Rect::new(0, 0, 2, 1)],
        };
        let dto: FrameDto = frame.into();
        assert_eq!((dto.width, dto.height), (2, 1));
        assert_eq!(dto.pixels, vec![1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(dto.revision, 42);
        assert_eq!(dto.generation, 0);
        assert_eq!(
            dto.dirty,
            vec![RectDto {
                x: 0,
                y: 0,
                width: 2,
                height: 1
            }]
        );
    }

    #[test]
    fn spec_et_export_va_et_vient() {
        let spec = NewDocumentSpecDto {
            name: "Test".into(),
            width: 640,
            height: 480,
            resolution: 72.0,
            color_space: "sRGB".into(),
            bit_depth: 8,
            background: "Blanc".into(),
        };
        let core: NewDocumentSpec = spec.into();
        assert_eq!(core.name, "Test");
        assert_eq!((core.width, core.height), (640, 480));
        assert_eq!(core.background, "Blanc");

        let settings = ExportSettingsDto {
            format: "jpeg".into(),
            quality: 0.8,
            scale: 0.5,
            profile: "sRGB".into(),
            keep_metadata: false,
            transparent: false,
        };
        let core: ExportSettings = settings.into();
        assert_eq!(core.format, "jpeg");
        assert_eq!(core.scale, 0.5);
    }

    #[test]
    fn fichier_export_devient_resultat() {
        let file = ExportFileDto {
            bytes: vec![1, 2, 3],
            file_name: "Test.png".into(),
            mime_type: "image/png".into(),
            message: "Export — Test.png".into(),
            width: 32,
            height: 16,
        };
        let result: ExportResultDto = file.into();
        assert_eq!(result.message, "Export — Test.png");
        assert_eq!((result.width, result.height), (32, 16));
    }

    #[test]
    fn erreurs_io_et_couleur_conservent_le_code() {
        let io: ImaginError = imagin_io::IoError::new("unsupported_format", "Codec absent").into();
        assert_eq!(io.code, "unsupported_format");
        assert_eq!(io.message, "Codec absent");
        use imagin_color::ColorProfile;
        let color =
            imagin_color::convert_rgba8(&[0, 0, 0, 255], ColorProfile::Srgb, ColorProfile::Srgb)
                .err();
        assert!(color.is_none());
        let too_short =
            imagin_color::convert_rgba8(&[0, 0, 0], ColorProfile::Srgb, ColorProfile::DisplayP3)
                .expect_err("longueur invalide");
        let mapped: ImaginError = too_short.into();
        assert_eq!(mapped.code, "invalid_length");
    }
}
