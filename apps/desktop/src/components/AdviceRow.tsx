import * as api from "../lib/api";
import { formatSize } from "../lib/format";
import type { Advice } from "../lib/types";
import { Glyph, Icon } from "./Icon";

/** Space the app cannot free itself: says what it is and where to go. */
export function AdviceRow({ advice }: { advice: Advice }) {
  const { action, link } = advice;
  return (
    <li className="row advice">
      <div className="row-head">
        <span className="check-gap" />
        <span className="glyph">
          <Glyph id={advice.ruleId} category={advice.category} />
        </span>
        <span className="row-text">
          <span className="row-name">{advice.title}</span>
          <span className="row-what" title={advice.detail}>
            {advice.detail}
          </span>
        </span>
        {advice.size > 0 && <span className="row-size">{formatSize(advice.size)}</span>}
        {action && link && (
          <button className="button small" onClick={() => void api.openSettings(link)}>
            {action}
            <Icon name="external" size={12} />
          </button>
        )}
      </div>
    </li>
  );
}
