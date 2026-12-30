# Vérifier un raccord et exporter un extrait

Ouvrez **Mouvement** avec `./run.sh --motion` depuis `app/`. Le raccord
entre les deux paysages se trouve à quatre secondes, à l’image 100.
L’image 0 est la première du film.

1. Appuyez sur **X**. La règle souligne le plan de la piste active qui se
   trouve sous la tête. Dans un vide, la plage existante reste intacte.
2. Cliquez sur **Plage** dans la timeline ou utilisez **Ctrl+Maj+G**.
   Saisissez **75**, appuyez sur **Tab**, puis saisissez **124**. Vous
   pouvez aussi entrer `00:00:03:00` et `00:00:04:24` à 25 images/s.
   La durée annoncée doit être de **50 images**, soit deux secondes.
3. Choisissez **Boucle**. La lecture traverse le raccord puis revient
   à la première image de l’extrait. **K** suspend sur la position
   courante. **Espace** pendant la lecture ramène la tête à son point
   de départ. Avec **Maj+Espace**, écoutez une fois et revenez au départ.
4. Appuyez sur **Ctrl+E**. Vérifiez le nom du projet, la révision, le
   format et la dernière image incluse. Choisissez un fichier neuf,
   contrôlez la destination et confirmez. Vous pouvez effacer la plage
   avec **Alt+X** après confirmation. Le rendu conserve les 50 images.

![Plage de travail dans la démo Mouvement, avant ajustement](plage-0.12.png)

## Ajuster sans déplacer les plans

| Geste | Résultat |
|---|---|
| **Ctrl+←** ou **Ctrl+→** | Atteindre le bord de plan précédent ou suivant sur la piste active, y compris les deux côtés d’un vide. |
| **I** puis **O** | Poser l’entrée puis la dernière image incluse à la tête. La même image aux deux bornes donne une image. |
| **Maj+I** ou **Maj+O** | Rejoindre la première ou la dernière image incluse. |
| Glisser **I** ou **O** sur la règle | Lire le code temporel en cours de geste. Relâcher pour valider ou presser **Échap** pour abandonner. |
| **Maj+X** puis **Maj+Z** | Cadrer la plage, puis afficher à nouveau toute la séquence. |
| **Ctrl+Maj+G** | Passer d’un champ à l’autre par **Tab**. Ajuster avec **↑** ou **↓**, caler sur la **Tête**, valider par **Entrée** ou annuler par **Échap**. |
| **Ctrl+Maj+Espace** | Activer ou arrêter la lecture en boucle de la plage. La commande de boucle autour d’une coupe garde sa fonction propre. |

La sortie du panneau est **incluse**. Le trait de droite sur la règle
vient juste après cette image. Une borne omise suit le début ou la fin
de la séquence. Si une nouvelle marque posée au clavier dépasse l’autre,
l’autre redevient implicite. Dans le panneau de précision, les deux
champs restent modifiables et la validation attend une plage correcte.

La plage appartient à la fenêtre et reste utilisable en lecture seule.
Elle ne crée aucune entrée dans Annuler et elle disparaît au changement
de projet. **X** utilise le plan pour choisir les dates. À ces dates,
l’extrait conserve toutes les pistes, le mixage et les titres du montage.

## Vérifier la même portion dans un terminal

Le terminal emploie la borne de fin **exclue**. Pour contrôler le fichier
Matroska sans perte produit à l’étape 4 sur la démo Mouvement inchangée,
remplacez le nom du fichier dans cette commande.

```sh
./target/release/genmovie-render verify --motion --start 75 --end 125 --input "Extrait.mkv"
```

Le contrôle attend 50 images et 96 000 trames stéréo à 48 kHz. Le
[registre des essais](VALIDATION.md) décrit également la comparaison avec
le film entier.
