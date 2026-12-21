# LYR-10 — Calques de réglage non destructifs

- Statut : implémenté et validé (réserves de composition et d'historique ci-dessous)
- Domaine : calques / couleur
- Cible : V1
- Jalon : M5

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:apply-adjustment — https://support.apple.com/guide/pixelmator-pro/apply-adjustment/mac | 2026-12-14 | Guide v5.0 : application d'un réglage sous forme de calque non destructif agissant sur les calques situés en dessous, avec visibilité, opacité, masque et possibilité de le désactiver ou de le supprimer (reformulé). |
| SRC-02 | G:layers-intro — https://support.apple.com/guide/pixelmator-pro/layers-intro/mac | 2026-12-14 | Guide v5.0 : pile de calques ordonnée du haut vers le bas et composition des calques (reformulé). |
| SRC-03 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Liste `adjustments` : 18 descripteurs (`exposure`, `whiteBalance`, `levels`, `curves`, `clarity`, `hsl`, `vibrance`, `colorBalance`, `channelMixer`, `monochrome`, `colorReplace`, `invert`, `lut`, `sharpen`, `denoise`, `deband`, `colorMatch`, `superResolution`) avec identifiants, noms, catégories et contrôles. |
| SRC-04 | `core/pixelity-core/src/layer.rs`, `tree.rs`, `core/pixelity-app/src/session.rs`, `docs/adr/0017-historique-instantanes-cow.md` | 2026-12-14 | `LayerKind::Adjustment`, `Layer.adjustment_instance`, `LayerNode.adjustment`, `AppliedAdjustment::owner_id` (`adj:<instance>`), insertion en tête, lien calque ↔ instance, historique par instantanés COW. |
| SRC-05 | `docs/FEATURES.md` §2 (LYR-10) et `docs/PLAN.md` §5 (M5) | 2026-12-14 | Priorité V1 ; M5 : les 18 réglages de l'interface, calques de réglage, presets, avant/après. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Appliquer un ou plusieurs réglages à une image sans écraser les pixels : chaque réglage vit
dans un calque dédié qui transforme à la volée tout ce qui est composé en dessous de lui, et
reste modifiable, masquable, désactivable, réordonnable et réversible.

## Comportement attendu

- Entrées : identifiant et métadonnées d'un réglage du catalogue (`AdjustmentInfo`),
  dérogations de contrôles dans `ControlStore` sous la clé `adj:<instance>`, propriétés du
  calque (visibilité, opacité, mode de fusion, masque, verrouillage, position dans l'arbre),
  commandes de session (`ApplyAdjustment`, `RemoveAdjustment`, `ToggleAdjustment`, mise à
  jour des contrôles, changement d'opacité/mode/visibilité/masque), état `previewBypass`.
- Sorties : arbre de rendu `DocModel` où chaque nœud `NodeKind::Adjustment` porte un
  `AdjustmentOp` résolu (ou `None` si désactivé/contourné) ; pixels composés modifiés pour les
  calques situés en dessous ; snapshot de session exposant la liste des réglages appliqués et
  le calque lié.
- Non destructif : oui — aucune tuile n'est modifiée par un réglage ; les paramètres, le
  calque et l'instance sont stockés dans l'état et les instantanés d'historique (ADR-0017).
- Interaction avec : pile de calques et groupes, modes de fusion et opacité, masques bitmap,
  historique, presets (ADJ-13), copier/coller (ADJ-14), comparaison avant/après (ADJ-15),
  rendu CPU/GPU (même plan de rendu), preview/final.

## Paramètres

### Propriétés du calque de réglage

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| `kind` | nature | `adjustment` | `adjustment` | `LayerKind::Adjustment` / `NodeKind::Adjustment`, sans contenu raster. |
| `name` | chaîne | non vide | `Réglage — <nom du réglage>` | Nom modifiable par l'utilisateur (LYR-13). |
| `subtitle` | chaîne optionnelle | — | résumé du descripteur | Métadonnée d'interface non composée. |
| `adjustment_instance` | chaîne | unique | `adj-N` | Lien vers l'instance `AppliedAdjustment` ; clés de contrôles `adj:adj-N` (préfixe `adj:` + identifiant d'instance). |
| `visible` | booléen | 0 / 1 | 1 | Calque masqué ⇒ opérateur contourné. |
| `enabled` (instance) | booléen | 0 / 1 | 1 | Désactivation logique du réglage, indépendante de la visibilité du calque. |
| `opacity` | curseur | 0..1 | 1 | Dose le mélange entre image sous-jacente et image réglée. |
| `blend` | choix | 27 modes de `blendModes` | Normal | Mode de fusion du résultat réglé sur l'image sous-jacente ; `Traversant` traité comme `Normal` pour un calque de réglage. |
| `mask` | masque bitmap optionnel | couverture 0..1 | absent (couverture 1) | Module l'application du réglage pixel par pixel. |
| `locked` | booléen | 0 / 1 | 0 | Empêche les modifications du calque ; le rendu continue de l'appliquer. |

### Résolution des contrôles

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| `adjustment_id` | chaîne | id du catalogue | — | Ex. `exposure`, `whiteBalance`, `curves`, `sharpen` ; détermine l'opérateur. |
| `owner_id` | chaîne | `adj:<instance_id>` | — | Propriétaire des dérogations dans `ControlStore` ; veille à ne pas confondre instance (`adj-1`) et propriétaire (`adj:adj-1`). |
| Valeur de contrôle | nombre / choix | plage du descripteur | défaut du descripteur | Toute valeur absente retombe sur le défaut du catalogue. |

## Algorithme de référence

Défini par nous dans l'arbre de rendu et la session ; compatible avec le modèle M3/M4
(`LayerNode`, `DocModel`, composition par tuiles).

1. **Création d'un calque de réglage** : `ApplyAdjustment(info)` alloue un identifiant
   d'instance unique `adj-N` et un identifiant de calque `l-M`, ajoute une `AppliedAdjustment`
   active dans la liste des réglages appliqués et insère un calque `LayerKind::Adjustment`
   nommé `Réglage — <info.name>` avec sous-titre `info.summary` **au-dessus du calque
   sélectionné** (ou en tête de pile s'il n'y a pas de sélection / document vide). Le calque
   porte `adjustment_instance = Some("adj-N")`. L'opération crée une entrée d'historique
   « Réglage — <nom> ». Les valeurs de contrôles initiales sont les défauts des descripteurs
   du catalogue (aucune dérogation stockée).
2. **Lien calque ↔ instance de contrôles** : chaque calque de réglage référence exactement
   une instance (`adjustment_instance`), et chaque instance possède exactement un calque lié
   dans la vue aplatie. Les valeurs modifiées par l'UI sont écrites dans `ControlStore` sous
   `owner_id = "adj:" + instance_id`, `control_id` du descripteur (`exposure`, `temperature`,
   `band`, `interpolation`…). La résolution d'un opérateur lit les dérogations du propriétaire
   puis complète avec les défauts du catalogue ; une valeur de type incorrect ou non finie est
   ignorée/ramenée au défaut sans panique. La suppression de l'instance réinitialise le
   propriétaire (`reset_owner`) pour purger ses clés ; la suppression du calque lié supprime
   l'instance correspondante.
3. **Activation effective** : un calque de réglage est actif pour le rendu si et seulement si
   `visible = true`, `enabled = true` (instance), `opacity > 0`, et `previewBypass = false`.
   Sinon son `AdjustmentOp` est omis (`LayerNode.adjustment = None`) et le calque est
   traversant (aucune modification des pixels). Un masque dont la couverture est nulle pour
   tous les pixels produit localement le même effet qu'un contournement. Un réglage dont
   l'identifiant est inconnu ou dont les paramètres sont neutres (`is_neutral`) est traversant.
4. **Ordre de composition** : l'arbre est parcouru des feuilles vers la racine ; dans chaque
   groupe, les enfants sont évalués du bas de pile (dernier de `children`) vers le haut
   (premier). On maintient un tampon de fond accumulé `B` (linéaire prémultiplié) pour la
   portée courante :
   - un calque raster/texte est composé sur `B` selon son opacité, son mode de fusion, son
     masque et sa transformation (règles M3/M4) ;
   - un calque de réglage rencontré calcule `A = op(B)` (application de l'opérateur au fond
     accumulé **dans la portée du groupe**, pixel par pixel ; les pixels de `B` totalement
     transparents restent transparents) ; puis `B ← mélange(B, A, opacité, masque, mode de
     fusion)` : avec `Normal`, `B = lerp(B, A, α)` où `α = opacity × couverture_masque(x,y)`
     (borné `[0,1]`), les autres modes utilisant les formules W3C/PDF de
     `pixelity_core::blend` en linéaire prémultiplié. `A` et `B` ont la même prémultiplication ;
     l'alpha du résultat reste celui du fond (un réglage ne crée pas de pixels sur du vide) ;
   - un groupe est composé dans une portée propre si son opacité/masque/mode l'exige (règle
     M3) ; un calque de réglage placé dans ce groupe n'affecte que le fond accumulé des
     frères situés sous lui **dans ce groupe**, puis le groupe est composé sur le fond
     extérieur. Un calque de réglage ne modifie jamais les calques situés au-dessus de lui
     dans le même groupe ni les calques hors de son groupe.
   - Exemple d'ordre : `calque bas → réglage A → calque haut → réglage B` : `B` reçoit
     d'abord le calque bas réglé par A, puis le calque haut, puis B s'applique à l'ensemble.
     L'ordre des réglages est non commutatif (un réglage peut précéder ou suivre un calque
     raster).
5. **Résolution au rendu** : le `DocModel` est immuable ; chaque changement de contrôle,
   d'opacité, de mode, de visibilité, d'activation, de masque ou de position produit un
   nouveau modèle (instantané COW) et une nouvelle révision de rendu. Les opérateurs sont
   résolus une fois par calque actif dans l'ordre de la pile, puis appliqués lors de la
   composition des tuiles. Les opérateurs spatiaux (clarté, netteté, etc.) reçoivent la marge
   de voisinage et étendent leur domaine aux tuiles adjacentes ; les opérateurs ponctuels
   s'appliquent pixel par pixel. La preview et le rendu final partagent exactement le même
   modèle et les mêmes opérateurs.
6. **Désactivation, suppression, contournement avant/après** : `ToggleAdjustment(instance)`
   inverse `enabled` de l'instance liée et crée une entrée d'historique (le calque reste dans
   la pile) ; masquer le calque (`visible = false`) produit le même effet de rendu sans
   changer `enabled`. `RemoveAdjustment(instance)` retire l'instance de la liste, purge
   `reset_owner("adj:" + instance)`, supprime le calque lié (par `adjustment_instance`, pas
   par nom, afin de distinguer plusieurs instances du même réglage) et crée une entrée
   d'historique. L'état `previewBypass` (ADJ-15) omet tous les opérateurs du modèle de vue
   sans toucher aux calques, contrôles ou à l'historique ; le relâchement restaure le rendu
   exact.
7. **Historique** : comme le calque, l'instance `AppliedAdjustment` et les dérogations
   `ControlStore` font partie de l'état d'historique, toute commande est réversible par
   instantané : appliquer, supprimer, activer/désactiver, changer opacité/mode/masque/position,
   modifier un contrôle. Les glissements continus de curseur sont coalescés en une entrée
   lors de la validation ; les commandes sans changement effectif (même valeur, réglage déjà
   neutre, suppression d'un identifiant absent) n'ajoutent pas d'entrée. Undo/redo restaurent
   exactement calques, liens, instances, contrôle et rendu.
8. **Interface et pont** : Flutter affiche les réglages appliqués et les calques liés à partir
   du snapshot ; les commandes typées (`ApplyAdjustment`, `RemoveAdjustment`,
   `ToggleAdjustment`, `SetNumber`, `SetChoice`, `ResetOwner`, `SetLayerOpacity`,
   `SetLayerBlend`, `ToggleLayerVisibility`, `MoveLayer`…) sont les seules voies de mutation.
   Les presets, copier/coller et avant/après réutilisent ces mêmes commandes et l'état de
   session, sans chemin de rendu spécial.

## Cas limites

- Calque de réglage en bas de pile (aucun calque en dessous) ou document vide/transparent :
  `B` est transparent, `op(B)` reste transparent ; aucun pixel n'est inventé.
- Calque de réglage au-dessus de tout : il s'applique à tous les calques inférieurs, y compris
  les autres calques de réglage.
- Plusieurs instances du même réglage (ex. deux `Exposure`) : identifiants et propriétaires
  distincts (`adj:adj-1`, `adj:adj-2`), ordre de pile respecté, suppression de l'une ne
  touche pas l'autre (link par `adjustment_instance`).
- Opacité 0, masque entièrement noir, calque masqué ou instance désactivée : rendu identique
  au contournement, état conservé.
- Mode de fusion autre que Normal : mélange réglé/fond par les formules M3 avec la couverture
  `opacity × mask` ; tester notamment Produit, Superposition, Lumière douce ; `Traversant` est
  assimilé à Normal pour un calque de réglage (réservé aux groupes).
- Calque verrouillé : le rendu continue d'appliquer le réglage ; les commandes de mutation du
  calque/contrôles sont refusées ou sans effet selon les règles de verrouillage de la session,
  sans modifier silencieusement le rendu.
- Masque partiel : couverture multipliée par l'opacité, arrondie de façon déterministe en
  composition ; les bords du masque suivent les conventions M3 (canal alpha/couverture).
- Groupe isolé : le réglage à l'intérieur d'un groupe n'agit que sur le fond du groupe ; un
  réglage extérieur placé au-dessus du groupe agit sur le groupe déjà composé.
- Recadrage/rotation de vue : les opérateurs ponctuels s'appliquent aux pixels du canevas de
  sortie composition faite ; les opérateurs spatiaux travaillent en coordonnées de sortie avec
  la vue déjà appliquée par la composition M4.
- Historique plein : les instantanés restent partagés COW ; le budget est géré par ADR-0017
  sans dupliquer les tuiles.
- Changement de profil de document : le réglage reste lié et s'applique dans l'espace de
  travail linéaire après décodage des tuiles dans le nouveau profil.
- Valeur de contrôle non finie, choix hors liste : remplacée par le défaut sans panique ; un
  identifiant d'instance absent lors d'une commande est ignoré sans entrée d'historique.

## Critères d'acceptation

- [ ] Un calque de réglage affecte exactement les calques situés en dessous de lui et jamais
      ceux situés au-dessus ; golden dédié sur pile `raster → réglage → raster`.
- [ ] Ordre non commutatif vérifié : deux réglages inversés dans la pile produisent deux
      rendus distincts documentés (ex. exposition puis contraste vs contraste puis exposition).
- [ ] Opacité `0`/`1` et valeurs intermédiaires : à `1` le résultat est le réglage complet, à
      `0` l'image est inchangée (pixel-exact), à `0,5` interpolation linéaire `lerp` exacte en
      linéaire prémultiplié pour `Normal`.
- [ ] Masque : couverture nulle = pixel inchangé, couverture 1 = réglage complet, couverture
      partielle conforme à `α = opacity × mask` ; modes de fusion conformes aux formules M3.
- [ ] Désactivation (`enabled = false`) et masquage (`visible = false`) produisent un rendu
      identique au contournement ; `previewBypass` contourne tous les réglages sans entrée
      d'historique et sans changer la révision de document.
- [ ] Lien calque ↔ instance : appliquer crée `adj-N` et `l-M` liés et propriétaire
      `adj:adj-N` ; supprimer purge les contrôles et le calque ; deux instances identiques
      restent indépendantes ; undo/redo restaurent exactement calques, instances et contrôles.
- [ ] Preview et rendu final identiques (même `DocModel`, mêmes opérateurs) ; aucun calcul de
      pixels de réglage en Flutter.
- [ ] Performance : application d'un réglage 12 MP ≤ 300 ms ; empilement de plusieurs calques
      de réglage dans le budget de composition/viewport §6 ; sliders en preview ≥ 30 fps via
      invalidation des zones sales et cache.
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- La sémantique précise du calque de réglage est **définie par nous** : il transforme le fond
  accumulé sous lui dans sa portée de groupe, ne crée pas de pixels sur du vide, et combine
  son résultat avec le fond via opacité, masque et mode de fusion (formules M3). La référence
  documente un calque non destructif agissant sur les calques inférieurs sans publier son
  modèle de composition exact.
- Un calque de réglage porteur d'un mode de fusion non Normal mélange le résultat réglé sur le
  fond ; `Traversant` est réservé aux groupes et assimilé à `Normal` pour un réglage.
- En M5, les calques de réglage sont des nœuds de la pile (pas de sous-calque « clipped »
  ni de groupe de réglages imbriqué spécifique) ; ils suivent l'indentation des groupes de la
  vue aplatie comme les autres calques.
- Certains réglages du catalogue livrés en M5 ont un comportement neutre documenté sans
  source/modèle (`lut` sans fichier, `colorMatch` sans source, `superResolution` sans modèle
  ML) ; leur calque de réglage existe et reste réversible même s'il ne modifie aucun pixel.
- Les entrées d'historique et les métadonnées de réglage ne reprennent aucun libellé ni
  structure propriétaire ; les noms affichés proviennent du catalogue interne.

## Adaptations Android

- Ajout d'un réglage depuis le panneau : appui sur un descripteur crée le calque de réglage
  au-dessus du calque sélectionné et ouvre ses contrôles (cibles ≥ 48 dp) ; le panneau des
  calques affiche le calque avec son icône de réglage, sa visibilité et permet de le
  réordonner par glisser (poignée dédiée), de le renommer, le dupliquer, le supprimer.
- La désactivation rapide se fait par l'interrupteur du calque ou l'œil ; l'opacité, le mode
  de fusion et le masque utilisent les mêmes contrôles que les autres calques.
- Pendant le glissement d'un curseur de réglage, l'aperçu du viewport est mis à jour via
  anti-rebond Rust (≥ 30 fps) ; relâchement = une entrée d'historique. L'appui maintenu
  avant/après (ADJ-15) est accessible sans quitter le panneau.
- Mode tablette : panneau unique à droite (ADR-0014), colonne de calques et panneau de
  réglages adaptés aux grands écrans ; thème sombre par défaut, retour haptique optionnel,
  aucun libellé de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M5 | Validé (arbre de rendu, ordre, masque, opacité, mode de fusion, alpha) avec réserves | Tests lib `pixelity-core/src/render.rs` (`reglage_exposition_eclaircit_en_dessous_et_pas_au_dessus`, `reglage_opacite_visibilite_absence_et_neutre`, `reglage_masque_binaire_et_doux`, `reglage_masque_suit_transformation_et_groupe_isole`, `reglage_mode_produit_borne_et_attendu`, `reglage_seul_reste_transparent`, `reglage_preserve_alpha_premultiplie`, `from_layers_with_render_transmet_les_reglages_par_id`) ; `core/pixelity-render-cpu/tests/m5_adjustments.rs` (4 tests : multi-tuiles/renderer, masque suivant la vue, inversion Alpha par calque, profil transmis) ; `core/pixelity-app/tests/m5_adjustments.rs` (6 tests) ; goldens `m5_adjustment_mask_opacity`, `m5_exposure_wb`, `m5_levels_curves` ; corpus `m5_color_corpus.rs` (neutralité, alpha, scénario masqué) ; UI `ui/test/m5_adjustments_test.dart` (édition `adj:adj-1`, réinitialisation, avant/après). Réserves : l'ajout insère en tête de pile (`layers.insert(0, …)`) et non au-dessus du calque sélectionné ; `RemoveAdjustment`/`ToggleAdjustment` et les mutations de contrôles invalident le rendu sans créer d'entrée d'historique (seuls `ApplyAdjustment(WithControls)` et `SetDocumentProfile` en créent) ; un groupe traversant à opacité 1 sans masque partage le tampon du parent (isolation vérifiée pour un groupe isolé à opacité 0,5) ; le contrôle `clip` et les options de calque du panneau (`adjLayer:`) n'ont pas d'effet moteur, l'opacité/mode de fusion du calque passant par les commandes de session/panneau Calques. |
