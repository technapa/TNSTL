// Applique le thème enregistré avant le premier rendu (évite l'éclair blanc en thème sombre).
(function () {
  try {
    var t = localStorage.getItem('tnstl_theme') === 'dark' ? 'dark' : 'light';
    document.documentElement.setAttribute('data-theme', t);
    document.documentElement.style.background = t === 'dark' ? '#16191E' : '#EEF1F5';
  } catch (e) {
    /* stockage indisponible : thème clair */
  }
})();
