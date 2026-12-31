(() => {
  const note = document.querySelector('.PageRoot--Note');
  if (!note) return;

  // Notion often inserts empty paragraphs and columns between music embeds.
  for (const block of note.querySelectorAll('.Paragraph, .ColumnList')) {
    if (!block.textContent.trim() && !block.querySelector('img, iframe, audio, video, svg, input, button, a, embed, object')) {
      block.hidden = true;
    }
  }

  note.addEventListener('play', event => {
    if (!event.target.matches('audio, video')) return;
    for (const player of note.querySelectorAll('audio, video')) {
      if (player !== event.target) player.pause();
    }
  }, true);

  for (const player of note.querySelectorAll('.MusicCard audio')) {
    player.addEventListener('error', () => {
      const status = player.parentElement.querySelector('.MusicCard__Status');
      if (status) status.hidden = false;
    });
  }
})();
