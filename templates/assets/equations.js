function renderEquation(element, source = element.textContent) {
  try {
    katex.render(source, element, {
      displayMode: element.classList.contains('equation-block'),
      trust: false,
      throwOnError: true,
      maxSize: 100
    });
    element.removeAttribute('data-math-error');
    return true;
  } catch (error) {
    element.textContent = source;
    element.dataset.mathError = error.message;
    return false;
  }
}

document.querySelectorAll('.equation-block, .equation-inline').forEach(el => renderEquation(el));
