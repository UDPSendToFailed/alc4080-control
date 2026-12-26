/**
 * Mounts an element directly onto document.body so fixed overlays and popovers
 * escape ancestor overflow clipping and transform containing blocks.
 */
export function portal(node: HTMLElement) {
  document.body.appendChild(node);
  return () => {
    node.remove();
  };
}
