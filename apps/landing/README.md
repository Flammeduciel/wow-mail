# Site MailYo

Site statique (HTML + CSS, sans dépendance ni outil de build) : page d'accueil,
politique de confidentialité et conditions d'utilisation. Il reprend la palette
« encre » de l'application (`apps/mail/src/ui/theme.ts`) et suit le thème clair/sombre du
navigateur.

| Fichier                 | Rôle                                               |
| ----------------------- | -------------------------------------------------- |
| `index.html`            | Page d'accueil (thème sombre, `home.css`, `home.js`) |
| `confidentialite.html`  | Politique de confidentialité (exigences Google)    |
| `conditions.html`       | Conditions d'utilisation                           |
| `privacy.html`          | Privacy Policy (anglais)                           |
| `terms.html`            | Terms of Service (anglais)                         |
| `styles.css`            | Styles des pages légales                           |
| `assets/`               | Icône, logos des messageries, captures de l'app (`screens/`), polices (Bricolage Grotesque et Inter, licence OFL) |

Après une modification de `home.css` ou `home.js`, incrémenter `?v=N` dans `index.html` : sinon les navigateurs et Cloudflare peuvent garder l'ancienne version plusieurs heures.

Aperçu local : ouvrir `index.html` dans un navigateur, ou `npx serve apps/landing`.

## Déploiement (Dokploy)

Application, source GitHub, branche `master`, puis :

- Build Path : `/` (racine du repo)
- Build Type : Dockerfile
- Docker File : `apps/landing/Dockerfile`
- Docker Context Path : `apps/landing`
- Domaine : port `80`, HTTPS
- Watch Paths (facultatif) : `apps/landing/**`

Test local : `docker build -t mailyo-site apps/landing && docker run -p 8080:80 mailyo-site`.

## Identité

Nom affiché (identique à l'écran de consentement OAuth) : **Wouah Mail**, aussi publiée
sous le nom MailYo. Éditeur : Flamme WASSANGOU (République du Congo). Contact :
flammewassangou@gmail.com.

## Console Google (écran de consentement OAuth)

1. Héberger le dossier sur un domaine à vous (GitHub Pages, Netlify, Cloudflare Pages…).
2. Vérifier ce domaine dans Google Search Console avec le même compte Google.
3. Dans « Écran de consentement OAuth » › « Branding » :
   - Page d'accueil de l'application : `https://<domaine>/`
   - Règles de confidentialité : `https://<domaine>/privacy.html` (version anglaise, la mieux lue par Google ; `confidentialite.html` en français)
   - Conditions d'utilisation : `https://<domaine>/terms.html` (`conditions.html` en français)
   - Domaines autorisés : `<domaine>`
   - Logo : `assets/icon-512.png` (carré, 120 px minimum).

La politique de confidentialité liste les autorisations réellement demandées par
l'app (`apps/mail/src/app/login.tsx`) : `gmail.modify`, `userinfo.email`,
`contacts.readonly`, et contient la mention
d'utilisation limitée (« Limited Use ») exigée par Google. Si une autorisation
change dans l'app, mettre à jour le tableau de la section 4.
