# DOC-04 — Autosave et reprise après crash (journal WAL)

- Statut : livré (M6, vérifié localement : 4 tests `pixelity-io/tests/wal.rs`, tests FFI et Dart ; WAL non mesuré dans `io_bench`)
- Domaine : documents
- Cible : V1
- Jalon : M6

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:save-close — https://support.apple.com/guide/pixelmator-pro/save-close/mac | 2026-12-14 | Guide v5.0 : conservation des modifications en cours et enregistrement explicite du document (reformulé). |
| SRC-02 | G:settings — https://support.apple.com/guide/pixelmator-pro/settings/mac | 2026-12-14 | Guide v5.0 : préférences de sauvegarde automatique et d'intervalle (reformulé ; comportement propre défini par nous). |
| SRC-03 | `docs/FEATURES.md` §1 (DOC-04, source O) et §12 (UI-11) | 2026-12-14 | DOC-04 autosave et reprise après crash (source O, V1, journal WAL) ; UI-11 préférences. |
| SRC-04 | `docs/ARCHITECTURE.md` §3.2, §5, §8.1, `docs/adr/0004-*.md` | 2026-12-14 | Journal de reprise après crash, port `DocumentJournal`, `record` appelé après chaque lot de commandes appliqué avec succès, stockage séparé du `.imgn`. |
| SRC-05 | `core/pixelity-io/src/wal.rs`, `core/pixelity-app/src/ports.rs`, `core/pixelity-app/src/archive.rs` | 2026-12-14 | Contrat : `WalJournal { path }`, `new`, `path`, `append(generation, archive)`, `append_bytes(generation, payload)`, `recover_last() -> Option<(u64, Vec<u8>)>`, `recover_archive() -> Option<SessionArchive>`, `reset()`, implémentation `DocumentJournal::record`, `SessionArchive` complet. |
| SRC-06 | `core/pixelity-app/src/session.rs`, `ui/lib/domain/session.dart`, `ui/lib/features/settings/settings_screen.dart` | 2026-12-14 | Préférences `autosave` (défaut vrai), `autosave_seconds` (défaut 60, curseur 15..300 s pas 15), contrat Dart `configureStorage(directory)` et `recoverAutosave()`, action « Dossier de travail » dans les réglages. |
| SRC-07 | `core/pixelity-core/src/document.rs`, `ui/lib/features/settings/settings_screen.dart` | 2026-12-14 | Libellé UI « Sauvegarde automatique — Journal de reprise après fermeture brutale ». |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Ne jamais perdre le travail d'édition en cours si l'application est fermée brutalement ou si
le processus est tué : chaque lot de modifications appliqué par la session est journalisé dans
un fichier append-only vérifié par CRC32, et au démarrage suivant l'application reprend la
dernière trame complète et valide, en ignorant proprement une queue tronquée ou corrompue.
Le journal peut être vidé par `reset`/`reset_autosave` (en M6 l'UI n'appelle pas ce reset automatiquement après un enregistrement).

## Comportement attendu

- Entrées : `SessionArchive` (état documentaire complet, identique à celui du `.imgn`) et
  numéro de génération `u64` fournis par l'acteur ; chemin de journal
  `<storage_dir>/autosave.imgn.wal` ; préférences `autosave` et `autosaveSeconds`
  (exposées mais non pilotes du rythme d'écriture en M6) ; répertoire configuré par
  `configureStorage(directory)` (Android : `getStorageDir` retourne `filesDir/autosave`).
- Sorties : trame journalisée sur disque (magie `IMGWAL1\n` 8 o + génération `u64` LE +
  longueur `u32` LE + CRC32 `u32` LE = en-tête 24 o, puis archive `.imgn`),
  `recover_last() -> Option<(generation, payload)>`, `recover_archive() -> Option<SessionArchive>`,
  `reset()` ; en cas d'erreur `IoError` typée (`io_error`, `invalid_wal`, `corrupt_archive`).
- Non destructif : oui — le journal est un miroir d'autosave ; il ne modifie jamais l'état
  de session en mémoire, ne crée aucune entrée d'historique et n'altère pas le document
  lorsqu'il est écrit. La reprise restaure un document complet dans une nouvelle session
  (historique undo neuf, état marqué non enregistré tant que l'utilisateur n'a pas sauvegardé
  explicitement).
- Interaction avec : acteur de session (`DocumentJournal`), format `.imgn` (la charge utile
  de chaque trame est une archive `.imgn` complète), enregistrement explicite SAF (reset),
  préférences de stockage, sécurité disque/mémoire.

## Paramètres

### Trame WAL

| Nom | Type | Taille / plage | Valeur | Remarque |
|---|---|---|---|---|
| Magie | 8 octets ASCII | `49 4D 47 57 41 4C 31 0A` (`"IMGWAL1\n"`) | fixe | Identifie une trame valide ; toute autre valeur interrompt la lecture. |
| `generation` | entier `u64` little-endian | 0..`u64::MAX` | génération de session | Écrite telle quelle après la magie. |
| `payload_length` | entier `u32` little-endian | ≤ `u32::MAX` (charge > 4 Gio refusée en `invalid_wal`) | — | Longueur exacte de la charge utile en octets. |
| `crc32` | entier `u32` little-endian | — | IEEE (`crc32fast`) | CRC32 calculé sur la charge utile seule. |
| `payload` | octets | `payload_length` | — | Pour `append` : archive `.imgn` complète (`write_archive`) ; pour `append_bytes` (tests) : charge arbitraire. |
| En-tête | **24 octets** | offsets `0..8`, `8..16`, `16..20`, `20..24` | — | Taille totale d'une trame = `24 + payload_length`. |

### Préférences et stockage

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `autosave` | booléen | vrai / faux | vrai | — | — | Préférence de session exposée ; en M6 elle ne désactive pas les écritures WAL (le journal écrit dès qu'il est configuré). |
| `autosaveSeconds` | entier | 15..300 | 60 | 15 | s | Préférence exposée ; sans effet sur le rythme WAL en M6 (pas de consolidation périodique). |
| `storage_dir` | chemin | répertoire accessible en écriture | répertoire interne de l'application (`filesDir/autosave` côté Android) | — | — | Configuré par `configureStorage`/`set_storage_dir`. |
| Chemin WAL | fichier | `<storage_dir>/autosave.imgn.wal` | créé à la demande | — | — | Android : `getStorageDir` retourne `filesDir/autosave`, soit `<filesDir>/autosave/autosave.imgn.wal`. Un seul journal actif (document courant). |
| Écriture | durabilité | `write_all` + `sync_data()` | — | — | — | Chaque trame est synchronisée avant de rendre la main ; `append` précède l'acquittement de la commande. |

## Algorithme / format de référence

Défini par nous, sans lien avec un format propriétaire.

1. **Format d'une trame** : enregistrement contigu little-endian :
   ```
   offset 0   : magie      "IMGWAL1\n" (8 octets)
   offset 8   : generation u64 LE (8 octets)
   offset 16  : length     u32 LE (4 octets)
   offset 20  : crc32      u32 LE (4 octets)
   offset 24  : payload    [u8; length] (archive .imgn ou octets de test)
   ```
   Le CRC32 couvre exactement les `length` octets de `payload` (pas l'en-tête). Une
   trame est **complète** si le fichier contient les 24 octets d'en-tête et au moins
   `length` octets après l'en-tête ; elle est **valide** si en plus le CRC32 recalculé
   égale le `crc32` stocké. Pour `recover_archive`, la charge utile doit aussi se décoder
   en `SessionArchive` via `read_archive`.
2. **Ouverture et répertoire (`new`, `configureStorage`, `set_storage_dir`)** :
   - `configureStorage(directory)`/`set_storage_dir(directory)` crée `directory` si
     nécessaire, construit un `WalJournal` sur `<directory>/autosave.imgn.wal` et
     l'envoie à l'acteur par `SetJournal` (une création impossible renvoie
     `storage_error`) ; un nouveau répertoire remplace le chemin précédent sans supprimer
     le fichier de l'ancien ;
   - `WalJournal::new(path)` retient le chemin sans créer le fichier ; l'ouverture
     effective (`append`, `reset`) crée les dossiers parents si besoin.
3. **Écriture (`append`, `record`, `append_bytes`)** :
   - `append(generation, archive)` sérialise d'abord l'archive avec
     `imgn::write_archive(archive)` puis appelle `append_bytes(generation, &payload)` ;
   - `append_bytes` convertit la longueur en `u32` (`invalid_wal` au-delà), calcule le
     CRC32, construit l'en-tête de 24 octets, ouvre le fichier en append binaire
     (création si absent), écrit la trame complète puis appelle `sync_data()` ;
   - **acteur** : après un lot de commandes éditées, `state.to_archive()` est déposée
     dans un **worker d'autosave dédié** (`pixelity-autosave`) qui coalesce les
     instantanés (seul le plus récent est conservé), attend un débounce de 400 ms
     d'inactivité puis appelle `journal.record(state.generation(), &archive)` hors du
     thread de session ; `flush_journal`/`flush_autosave` force l'écriture. Les
     commandes de vue/outil/préférences/sélection ne déclenchent pas d'écriture ;
     (correctif 2026-12-15 : remplace l'écriture synchrone avant acquittement qui
     bloquait le dessin sur 12 MP) ;
   - **best effort** : une erreur de journalisation est ignorée dans l'acteur ; elle
     n'annule ni la commande ni l'instantané/l'événement ;
   - coût : chaque trame embarque une archive `.imgn` **complète** (pas de delta), donc
     le coût est proportionnel à l'archive (≈ 191 ms hôte pour 12 MP avant disque et
     `sync_data`), exécuté dans le worker dédié après débounce et jamais dans la
     réponse de commande. Aucune compaction en M6.
4. **Reprise (`recover_last`, `recover_archive`, `recover_autosave`)** :
   - si le fichier n'existe pas, est vide ou ne commence pas par une trame valide :
     `Ok(None)` ;
   - parcourir le fichier depuis l'offset 0 : lire l'en-tête ; si la magie n'est pas
     `IMGWAL1\n`, si `offset + 24 + length` dépasse la taille du fichier ou si le CRC32
     ne correspond pas, **arrêter** le parcours et ignorer toute la queue (append-only,
     pas de resynchronisation) ;
   - sinon retenir la trame et avancer de `24 + length` ; continuer jusqu'à la fin ou
     première trame invalide ;
   - `recover_last()` renvoie `Ok(Some((generation, payload)))` de la dernière trame
     complète et CRC-valide, ou `Ok(None)` ;
   - `recover_archive()` parcourt les trames valides de la plus récente à la plus
     ancienne et retourne `Ok(Some(archive))` pour la première charge utile décodable
     par `imgn::read_archive` ; une trame CRC-valide mais indécodable est ignorée au
     profit de la précédente ; si des trames valides existent mais qu'aucune n'est
     décodable, l'erreur de décodage est renvoyée ; journal vide/absent/sans trame
     valide → `Ok(None)` ;
   - `recover_autosave` charge l'archive via `OpenArchive` (historique neuf) et retourne
     `true`, ou `false` si le journal est absent/illisible (l'état courant n'est pas
     modifié en cas d'échec de décodage remonté en erreur) ;
   - une erreur d'E/S de lecture renvoie `io_error` ; une corruption de queue est
     ignorée.
5. **Remise à zéro (`reset`, `reset_autosave`)** :
   - `reset` crée/vide le journal (`truncate`), appelle `sync_data()` et rend `Ok(())` ;
   - `reset_autosave` détache le journal, tronque le fichier s'il existe puis le
     réattache ; **en M6 l'UI ne l'appelle pas automatiquement après un enregistrement
     `.imgn` réussi** (primitive FFI présente, branchement à faire) ;
   - une annulation ou un échec d'enregistrement n'appelle pas `reset`.
6. **Erreurs typées** :
   - `io_error` : écriture/lecture/synchro/troncature impossible, disque plein,
     permission, répertoire non créable ;
   - `invalid_wal` : charge utile supérieure à `u32::MAX` ;
   - `corrupt_archive` : archive `.imgn` invalide rencontrée dans une trame au moment de
     `recover_archive` (si aucune trame valide n'est décodable, dernière erreur
     renvoyée) ; une queue WAL tronquée/corrompue n'émet pas cette erreur ;
   - `storage_error` (FFI) : création du répertoire de stockage impossible ;
   - `SessionError { code, message, detail }` est produit par
     `DocumentJournal::record`, sans panique.

## Cas limites

- Journal absent, vide ou sans trame complète : reprise `None`, démarrage normal.
- Queue tronquée dans l'en-tête (< 24 octets restants) ou la charge utile (longueur
  annoncée supérieure au reliquat) : dernière trame complète et valide précédente
  reprise ; queue ignorée.
- CRC32 incorrect sur la dernière trame : trame ignorée, reprise de la précédente.
- Corruption au milieu du fichier : arrêt à la première trame invalide, suite ignorée.
- `payload_length` absurde (proche de `u32::MAX`) : ignorée car `offset + 24 + length`
  dépasse le fichier, sans allocation.
- Génération 0 ou non strictement croissante : la reprise se fonde sur la position et le
  CRC ; la génération est une métadonnée.
- Archive vide/sans document : `write_archive` la refuse en `empty_archive` ; l'acteur ne
  journalise que si un document existe (`state.document_size().is_some()`).
- Disque plein ou coupure pendant `append` : trame partielle en queue, ignorée à la
  reprise ; l'erreur de journalisation est un best effort non bloquant.
- Coupure pendant `reset` : journal vide → reprise `None`.
- Préférences `autosave`/`autosaveSeconds` : exposées mais ne pilotent pas les écritures
  en M6 ; le journal écrit à chaque commande appliquée dès qu'un répertoire est configuré.
- Éditions fréquentes : un lot coalescé peut produire une trame par commande appliquée ;
  chaque trame coûte l'archive complète.
- Document 12 MP : archive volumineuse, encodée de façon asynchrone après un débounce
  de 400 ms ; un crash dans cette fenêtre peut perdre les dernières éditions non
  encore écrites (`flush_autosave` force l'écriture).
- Changement de répertoire en cours de session : le nouveau chemin est utilisé pour les
  écritures suivantes ; l'ancien fichier n'est pas supprimé.
- Échec de `reset_autosave` ou absence de fichier : `reset` crée un fichier vide si
  besoin ; `reset_autosave` ne touche pas un fichier absent.

## Critères d'acceptation

- [x] Aller-retour sans perte : `append(generation, archive)` puis `recover_archive()`
      restitue une `SessionArchive` égale à l'archive d'origine (test `record_via_trait_et_repli_sur_trame_precedente`, `imgn` round-trip).
- [x] Format de trame : magie `IMGWAL1\n`, génération `u64` LE, longueur `u32` LE, CRC32 IEEE sur
      la charge utile, en-tête 24 octets, charge utile = archive `.imgn` (`append_genere_des_trames_valides_et_recover`).
- [x] Écriture asynchrone coalescée (débounce 400 ms) et flush explicite quand un journal est branché
      (best effort, génération de l'état publié) ; aucune écriture pour une commande refusée.
- [x] Reprise : plusieurs trames valides ⇒ la dernière est renvoyée ; queue tronquée ou CRC
      invalide ⇒ la dernière trame valide précédente ; journal absent/vide ⇒ `None`
      (`crash_troncature_et_corruption_recuperent_la_trame_precedente`, `fichier_absent_aleatoire_ou_apres_reset`).
- [x] Journal corrompu au milieu : arrêt à la première trame invalide, queue ignorée.
- [x] Reset : `reset()` vide le journal (taille 0) et une reprise suivante renvoie `None`.
- [x] Configuration du stockage : `setStorageDir`/`configureStorage` crée le répertoire et le WAL
      `<dir>/autosave.imgn.wal` ; Android `filesDir/autosave`.
- [ ] Préférences `autosave`/`autosaveSeconds` : exposées dans l'UI ; non pilotées en M6
      (limite assumée, pas une fonctionnalité livrée).
- [x] Erreurs typées (`io_error`, `invalid_wal`, `corrupt_archive`, `storage_error`) remontées
      sans panique ; queue corrompue non bloquante.
- [ ] Reset automatique après enregistrement `.imgn` dans l'UI : primitive FFI disponible
      (`reset_autosave`), branchement non fait en M6.
- [x] Tests : 4 tests `pixelity-io/tests/wal.rs`, reprise WAL via FFI et Dart.
- [ ] Performance : reprise et coût d'écriture 12 MP sur appareil cible non mesurés ; coût
      hôte de l'archive complète documenté dans `docs/benchmarks/M6-io.md` §3 (≈ 191 ms/commande).
- [x] Aucun libellé de marque ; aucune archive propriétaire.

## Différences assumées

- Le WAL est un format propre à trames binaires (`IMGWAL1\n` + génération + longueur +
  CRC32 + archive `.imgn`) ; aucun mécanisme de la référence n'est repris.
- Chaque trame est un **instantané complet** de l'archive `.imgn`, pas un delta, et
  l'écriture a lieu **avant l'acquittement de chaque commande appliquée** (le seuil 60 s /
  50 commandes et `autosaveSeconds` ne sont appliqués ni ne pilotent le rythme en M6).
- Un seul journal actif (document courant) ; multi-documents et versions antérieures hors
  M6. L'historique undo/redo n'est pas journalisé (pile neuve à la reprise).
- Le journal n'est ni chiffré ni compressé, réside dans le stockage privé de
  l'application et n'est pas tronqué automatiquement après enregistrement en M6.
- Limites M6 : coût archive complète par commande (pas de delta/compaction/thread E/S),
  pas de reset WAL automatique côté UI, préférences d'autosave non pilotes, SAF/partage
  non testés sur appareil réel, copie presse-papiers V1.

## Adaptations Android

- `getStorageDir` retourne `filesDir/autosave` ; `configureStorage`/`recoverAutosave`
  sont appelés au démarrage par `initializeSessionStorage` (`ui/lib/core/startup.dart`).
- En cas de reprise, l'écran Documents affiche la bannière « Session récupérée »
  (`recovered-banner`) ; l'éditeur n'est pas ouvert automatiquement en M6.
- Les écritures WAL s'exécutent dans un thread `pixelity-autosave` dédié, hors du thread
  de session et hors du canal natif ; les erreurs sont ignorées (best effort). Les
  préférences « Sauvegarde automatique » et « Intervalle de sauvegarde » existent dans
  l'écran Préférences mais ne modulent pas les écritures WAL en M6.
- Aucune permission de stockage supplémentaire ; thème sombre par défaut, FR/EN.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M6 | Livré et vérifié localement (hôte) | `core/pixelity-io/src/wal.rs` (`IMGWAL1\n`, en-tête 24 o, `append`/`append_bytes` + `sync_data`, `recover_last`, `recover_archive`, `reset`, `DocumentJournal::record`) ; `core/pixelity-app/src/actor.rs` (journal avant `reply.send`, best effort) ; `core/pixelity-ffi/src/api/engine.rs` (`set_storage_dir` → `<dir>/autosave.imgn.wal`, `recover_autosave`, `reset_autosave`) ; `core/pixelity-io/tests/wal.rs` (4 tests verts) ; `pixelity-app/tests/m6_archive.rs` (4) ; tests FFI `reprise_autosave_via_le_pont` ; test Dart « reprise WAL après configuration du stockage » ; `ui/lib/core/startup.dart`. Limites : WAL non mesuré dans `io_bench`, coût archive complète par commande, pas de reset automatique UI, SAF/partage non testés appareil. |
