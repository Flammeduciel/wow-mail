// Lignes dépliables de la section « Un fil par personne » (une seule ouverte à la fois).
document.querySelectorAll('.rows .row').forEach((row) => {
  const btn = row.querySelector('.toggle');
  btn.addEventListener('click', () => {
    const opening = !row.classList.contains('open');
    document.querySelectorAll('.rows .row.open').forEach((r) => {
      r.classList.remove('open');
      r.querySelector('.toggle').setAttribute('aria-expanded', 'false');
      r.querySelector('.toggle span').textContent = 'Voir';
    });
    if (opening) {
      row.classList.add('open');
      btn.setAttribute('aria-expanded', 'true');
      btn.querySelector('span').textContent = 'Fermer';
    }
  });
});
