# ADR-0008 — Interface complète avant le moteur

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : D2 (cadrage), revue humaine
- **Jalon** : M1

## Contexte

Le plan initial livrait le cœur Rust d'abord, puis l'interface. Deux problèmes :

1. le périmètre fonctionnel (~118 capacités) n'est vérifiable que lorsqu'il est **visible** ;
2. chaque panneau écrit après coup risque de contraindre le domaine par accident.

L'utilisateur a tranché (D2) : première étape, une interface complète.

## Options

| Option | Avantages | Inconvénients |
|---|---|---|
| A — cœur d'abord | fondations solides, moins de dette UI | périmètre invisible, décisions d'UX tardives |
| B — interface d'abord, session locale | couverture vérifiable immédiatement, contrat stabilisé, démos précoces | risque de « faux » comportements, à remplacer |
| C — tranche verticale étroite | feedback réel | ne couvre pas l'inventaire |

## Décision

**Option B**, avec deux garde-fous :

1. l'interface ne parle qu'à `PixelitySession`, un contrat abstrait qui sera implémenté par le pont FFI ;
2. `MockSession` est explicitement un double de test, jamais une source de vérité métier : aucun calcul
   d'image n'est écrit en Dart, les valeurs sont locales et les actions non implémentées affichent
   leur jalon cible.

## Conséquences

- Positives : 100 % des fonctions de `FEATURES.md` ont un point d'entrée ; les descripteurs de contrôles
  (`ControlSpec`, `AdjustmentSpec`, `EffectSpec`) sont réutilisables côté Rust ; les captures d'écran
  documentaires existent dès M1.
- Négatives : certaines actions sont simulées (export, pipette, actions « M2 ») ; il faudra une passe
  de vérification fonctionnelle à chaque branchement.
- Impact : `ui/lib/domain/session.dart` est gelé à M1 ; toute évolution passe par un ADR. Le canevas
  utilise une illustration procédurale jusqu'aux frames du moteur.

## Réversibilité

Faible coût : le remplacement de `MockSession` par l'adaptateur FFI est un changement d'injection.
Les écrans ne changent pas ; seuls les widgets qui affichent des valeurs locales (`CanvasPreview`)
disparaissent au profit des frames.

## Références

- `docs/PLAN.md` §5 (M1), §11 (D1–D4)
- `docs/ARCHITECTURE.md` §6 (contrat FFI), §9 (Flutter)
- `ui/lib/domain/session.dart`
