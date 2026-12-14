# UI-03 / PLT-03 — Barre contextuelle, gestes tactiles et stylet

- Statut : implémenté
- Domaine : UI / plateforme
- Cible : UI-03 MVP ; PLT-03 V1
- Jalon : M4

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:tools — https://support.apple.com/guide/pixelmator-pro/pixe9d86732d/mac | 2026-12-14 | Guide v5.0 : outils de sélection, peinture, recadrage et transformation présentés avec leurs options contextuelles (reformulé). |
| SRC-02 | G:toolbar — https://support.apple.com/guide/pixelmator-pro/pixbb01478cd/mac | 2026-12-14 | Guide v5.0 : barre d'outils contextuelle dont les contrôles dépendent de l'outil actif (reformulé). |
| SRC-03 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Descripteurs des outils M4 (`selectRect`, `selectEllipse`, `lasso`, `polygon`, `wand`, `colorSelect`, `brush`, `erase`, `crop`, `arrange`) et de leurs contrôles. |
| SRC-04 | `docs/FEATURES.md` PLT-03 (source O) | 2026-12-14 | Besoin fonctionnel : stylet Android (pression, inclinaison, latence), S-Pen et USI ; aucune capture propriétaire utilisée. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Fournir une interface tactile et stylet complète pour les outils M4 : le panneau contextuel
expose les réglages de l'outil actif sans réécriture d'écran, le canevas distingue le geste
outil (un doigt/stylet) du pan/zoom (deux doigts), et le stylet transmet pression et
inclinaison au moteur de peinture avec une latence conforme au budget.

## Comportement attendu

- Entrées : événements pointeur Flutter (doigt, stylet, souris) convertis en coordonnées
  document, outil actif, valeurs des contrôles du descripteur, snapshot de session.
- Sorties : commandes typées vers la session Rust (sélections, gestes de pinceau/gomme,
  recadrage, transformations de calque, couleur de premier plan), aperçu local des overlays
  (forme de sélection, cadre de recadrage, poignées de transformation, curseur pinceau).
- Non destructif : oui — Flutter ne calcule aucun pixel de calque ; seuls des overlays d'aperçu
  sont dessinés localement, le résultat validé vient du cœur Rust.
- Interaction avec : snapshot enrichi (bornes de sélection, couleur de premier plan,
  transformations), historique (une entrée par geste), renderer Rust (frames de viewport),
  accessibilité et adaptation tablette.

## Paramètres

### Contrôles contextuels

Les contrôles et leurs plages sont ceux du catalogue UI (`ui/lib/domain/catalog.dart`), repris
dans les fiches de capacités :

| Outil | Contrôles principaux | Fiche |
|---|---|---|
| Rectangle / ellipse / lasso / polygone | Mode, Contour progressif, Lisser les bords, Lissage | `SEL-01-02-selections-geometriques.md` |
| Baguette magique / sélection par couleur | Tolérance, Contigu, Échantillonner tous les calques, Contour progressif ; Plage, Adoucissement | `SEL-03-04-baguette-plage.md` |
| Pinceau / gomme | Taille, Dureté, Opacité, Flux, Pression, Stabilisation, Mode de fusion ; Restaurer les pixels | `PNT-01-pinceau.md`, `PNT-02-gomme.md` |
| Recadrage | Proportions, Redressement, Grille, Supprimer les pixels hors zone | `CRV-01-recadrage-redressement.md` |
| Disposition / transformation | Miroir horizontal/vertical, Repères intelligents, Échelle proportionnelle | `CRV-07-LYR-16-transformation-libre.md` |

### Paramètres d'interaction (définis par nous)

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| Cible tactile minimale | dp | ≥ 48 | 48 | Boutons, poignées, curseurs (`docs/PLAN.md` §4.6). |
| Seuil de glissement avant outil | px écran | 2 | 2 | Évite un micro-déplacement involontaire ; le palier devient un appui simple. |
| Annulation par second doigt | règle | activée | activée | Un second doigt pendant un geste outil annule le geste outil et démarre pan/zoom. |
| Cadence d'envoi des échantillons pinceau | Hz | ≤ 120 | 120 | Lots coalescés par trame côté UI, ordre conservé. |
| Sensibilité pression / inclinaison | normalisée | 0..1 | 1 / normalisé | Transmises brutes dans `PointerSample` ; le moteur applique les réglages du pinceau. |
| Hystérésis du curseur pinceau | ms | 0 | 0 | Curseur dessiné localement à chaque événement, sans attente de frame Rust. |

## Algorithme de référence

1. **Panneau contextuel** : les contrôles sont générés à partir des descripteurs de
   `catalog.dart` (type, libellé, plage, défaut, pas, unité). Aucun écran spécifique n'est
   réécrit pour M4 ; les valeurs modifiées sont transmises aux commandes typées ou incluses
   dans les paramètres de l'outil au moment du geste.
2. **Répartition des gestes** :
   - un pointeur (doigt, stylet ou souris) actif sur le canevas applique l'outil actif :
     glissement de sélection, clic baguette, trait pinceau/gomme, cadre de recadrage,
     poignées de transformation ;
   - dès qu'un second pointeur est détecté, le geste outil en cours est annulé (sans entrée
     d'historique) et la session de vue passe en pan/zoom ; au relâchement, retour à l'outil
     actif sans rejouer le geste annulé ;
   - un appui simple (sans glissement au-delà du seuil) sur baguette/plage échantillonne la
     couleur et applique la commande.
3. **Aperçu local** :
   - sélection : rectangle, ellipse, tracé lasso/polygone et cadre englobant de la sélection
     active sont dessinés dans Flutter pendant le geste ; à la fin, la commande de sélection
     est envoyée et l'overlay définitif vient du snapshot (bornes) ;
   - recadrage : cadre, angle et grille (`cropOverlay`) sont dessinés localement ; validation
     par bouton/relâchement → `applyCrop` ; annulation → `clearCrop` ou retour à l'état
     précédent ;
   - pinceau/gomme : curseur circulaire ou elliptique (selon l'inclinaison) au diamètre
     effectif, mis à jour localement ; les échantillons sont envoyés par lots à
     `begin_stroke`/`update_stroke`/`end_stroke` (commandes typées de session) ;
   - transformation : poignées et contour transformé dessinés localement à partir de la
     transformation du snapshot ; validation → commande de transformation.
4. **Stylet** : Android fournit pression et inclinaison via l'API pointeur standard
   (`MotionEvent` / `PointerEvent` Flutter). Flutter normalise `pressure ∈ [0, 1]` et
   `tilt_x`, `tilt_y ∈ [−1, 1]`, complète à pression 1 et inclinaison 0 pour un doigt ou une
   souris, et transmet la séquence dans l'ordre. Le filtrage de paume est délégué à Android et à
   la règle du second doigt.
5. **Synchronisation** : les commandes Rust sont enfilées dans l'ordre (contrat `FfiSession`,
   ADR-0016) ; Flutter ignore les événements plus anciens que la génération de son snapshot ;
   les frames de viewport sont demandées selon la cadence anti-rebond M3.

## Cas limites

- Second doigt posé pendant un trait : trait annulé sans entrée d'historique ; si un lot avait
  déjà été envoyé, la session annule le geste ouvert (aucune entrée partielle).
- Perte de focus ou interruption système (notification, appel) pendant un geste : le geste est
  terminé ou annulé de façon déterministe, jamais laissé ouvert ; aucune entrée fantôme.
- Pointeur hors canevas ou hors document pendant un glissement : coordonnées bornées ou
  geste ignoré selon l'outil, sans panique.
- Stylet sans pression ni inclinaison (périphérique basique) : pression 1, inclinaison 0.
- Captures multi-touch accidentelles simultanées (trois doigts) : traitées comme pan/zoom tant
  qu'au moins deux pointeurs sont actifs ; le geste outil reste annulé.
- Rotation d'écran ou redimensionnement de fenêtre : coordonnées document recalculées depuis
  la transformation de vue, overlays recalculés sans déformer la sélection.
- Mode tablette deux volets : panneau contextuel et canevas redimensionnés ; cibles ≥ 48 dp
  conservées.
- Accessibilité : lecteur d'écran (TalkBack) annonce l'outil actif, les valeurs des contrôles
  et les actions de validation/annulation.

## Critères d'acceptation

- [ ] Tous les outils M4 ont un point d'entrée UI atteignable en ≤ 3 gestes et un panneau
      contextuel généré par descripteurs (`docs/PLAN.md` §7.2).
- [ ] `flutter analyze` sans avertissement ; tests de widgets et de gestes verts.
- [ ] Un seul doigt applique l'outil actif ; deux doigts pan/zoom ; un second doigt annule
      proprement le geste outil en cours.
- [ ] Aucun pixel de calque n'est calculé dans Flutter : seuls les overlays d'aperçu sont
      locaux ; le résultat final provient des commandes Rust.
- [ ] Pression et inclinaison stylet transmises à 120 Hz sans perte d'ordre ; trait continu à
      120 Hz et input-to-photon ≤ 50 ms sur appareil cible (`docs/PLAN.md` §6, DoD M4).
- [ ] Cibles tactiles ≥ 48 dp ; libellés sans vocabulaire de marque ; thème sombre par défaut.
- [ ] Snapshot enrichi consommé par l'UI : bornes de sélection, couleur de premier plan,
      transformations des calques, recadrage et dimensions effectives.
- [ ] `API_VERSION` 0.4.1 : commandes typées M4 (sélections, begin/update/end stroke,
      apply/clear crop, set/translate/flip/rotate/reset layer transform, foreground color)
      couvertes par les tests FFI Dart.
- [ ] Aucune régression des captures ou tests de parité M1/M3.

## Différences assumées

- Ergonomie tactile propre (Material 3, thème sombre, panneau contextuel existant) et non
  reproduction du chrome macOS/iPadOS ou d'une barre d'outils de marque.
- Le panneau contextuel reste généré par descripteurs côté Flutter en M4 ; sa génération depuis
  le cœur est prévue avec les réglages en M5 (`docs/ARCHITECTURE.md` §9).
- Deux doigts sont réservés au pan/zoom du canevas : la rotation/échelle des calques passe par
  des poignées et contrôles, pas par un geste de pincement sur le calque.
- Le curseur pinceau est un indicateur local simple (cercle/ellipse), sans aperçu de couleur
  ou de texture avancé.
- Aucune dépendance à Apple Pencil, à la pression Force Touch ou à des API Apple spécifiques ;
  seules les capacités pointeur Android S-Pen/USI sont utilisées.

## Adaptations Android

- Material 3, thème sombre par défaut, cibles ≥ 48 dp, mode tablette à deux volets.
- Un doigt/stylet outil, deux doigts pan/zoom ; retour haptique léger optionnel ; filtrage de
  paume délégué à Android.
- Gestion des interruptions système et de la rotation d'écran sans geste bloqué.
- Panneau contextuel en volet flottant existant (ADR-0009 à ADR-0015), sans dock ni panneau
  gauche supplémentaires.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M4 | Fiche rédigée (spécifié) | Revue croisée avec `ui/lib/domain/catalog.dart`, `docs/FEATURES.md` (UI-03, PLT-03), `docs/PLAN.md` §5–§7 et `docs/adr/0019-selections-masques-tuiles.md`, `docs/adr/0020-moteur-pinceau-transactions.md`, `docs/adr/0021-recadrage-vue-et-transformations.md` ; implémentation et tests M4 attendus. |
