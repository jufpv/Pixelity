# ADR-0018 — Modèle de rendu dérivé de la vue aplatie

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur
- **Jalon** : M3

## Contexte

L'interface de M1 a été construite sur une **vue aplatie** de calques
(`Vec<Layer>` : ordre du panneau, sous-titre, `depth` d'indentation, état
déplié). Cette vue est le contrat gelé entre Flutter et la session, couvert par
plus de 1 300 lignes de tests de parité et par les captures de référence.

M3 doit introduire un vrai document : arbre de calques, groupes imbriqués,
masques, contenu raster en tuiles, composition déterministe. Faire de l'arbre la
source de vérité obligerait à réécrire tous les commandes et à rejouer chaque
détail de la vue aplatie (ordre, profondeur, identifiants) — un risque de
régression élevé pour un gain nul côté interface.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| Remplacer la vue par l'arbre | modèle unique, plus propre | réécriture de la session et des tests de parité | régression UI |
| Deux sources de vérité tenues à la main | pas de dérivation | désynchronisation inévitable | bugs de rendu |
| Arbre **dérivé** de la vue, contenu séparé | zéro régression, modèle immuable pour le rendu | deux représentations à documenter | faible |

## Décision

- La **vue aplatie reste la vérité de l'interface** : `SessionState.layers`
  conserve la sémantique M1 (ordre, `depth`, identifiants, historique).
- Le **modèle de rendu** (`pixelity_core::tree::DocModel`) est construit depuis
  cette vue à chaque commande (`DocModel::from_layers`) :
  - les `depth` deviennent de vrais groupes imbriqués ;
  - l'ordre d'affichage est inversé pour la peinture (bas → haut) ;
  - les propriétés composées (visibilité, opacité, mode de fusion, transformation,
    masque) sont lues depuis la vue.
- Le **contenu raster** vit séparément dans `ContentMap` (tuiles et masques par
  identifiant de calque). Un calque sans contenu reste valide (texte, réglage,
  calque neuf).
- `DocModel` est **immuable** et bon marché à reconstruire (les tuiles sont des
  `Arc`) ; l'historique et le rendu en conservent des valeurs, jamais des
  références mutables.
- `DocModel.revision` change **uniquement** quand le rendu change : les
  commandes de vue (règles, grille, outil actif, préférences) ne l'incrémentent
  pas et ne réutilisent pas le cache.
- En M4, quand l'édition pixel arrive, le contenu reste adressé par calque et
  les tuiles passent en COW ; l'arbre pourra devenir la source de vérité sans
  changer le compositeur.

## Conséquences

- Positives : aucune régression de l'interface M1, un seul compositeur pur,
  testable sans UI, et des goldens reproductibles.
- Négatives / dette assumée : deux représentations coexistent ; les
  propriétés doivent être maintenues dans la vue (source) et l'arbre est
  reconstruit à chaque changement (coût négligeable : quelques nœuds).
- Impacts : `pixelity-app` (`document_model`, `render_revision`), `pixelity-ffi`,
  `pixelity-render-cpu`, docs `ARCHITECTURE.md` §3.
- Le mode de fusion inconnu d'un document importé retombe sur `Normal` ; un
  calque texte ou de réglage ne produit aucun pixel en M3 (M5/M7).

## Réversibilité

Faible coût : `DocModel` est une valeur dérivée. Si l'arbre devient la source de
vérité, la session générera la vue aplatie par un parcours inverse
(`DocModel::flatten`) et les tests de parité resteront le garde-fou.

## Références

- `docs/ARCHITECTURE.md` §3.1, §5
- ADR-0007 (tuiles), ADR-0017 (historique)
