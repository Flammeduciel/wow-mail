// Défilement continu des écrans : on double la série pour boucler sans saut.
const track = document.querySelector('.reel-track');
if (track) {
  [...track.children].forEach((shot) => {
    const copy = shot.cloneNode(true);
    copy.setAttribute('aria-hidden', 'true');
    copy.querySelectorAll('img').forEach((img) => { img.alt = ''; });
    track.appendChild(copy);
  });
}
