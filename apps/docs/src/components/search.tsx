"use client";

import {
  SearchDialog,
  SearchDialogClose,
  SearchDialogContent,
  SearchDialogHeader,
  SearchDialogIcon,
  SearchDialogInput,
  SearchDialogList,
  SearchDialogListItem,
  SearchDialogOverlay,
  type SearchItemType,
  type SharedProps,
  useSearch,
} from "fumadocs-ui/components/dialog/search";
import { useStaticSearch } from "fumadocs-core/search/client/orama-static";
import { useEffect, useState } from "react";
import { withBasePath } from "@/lib/site";

export function OmenaSearchDialog(props: SharedProps) {
  const [activeDescendant, setActiveDescendant] = useState<string>();
  const search = useStaticSearch({ from: withBasePath("/api/search") });

  useEffect(() => {
    if (!props.open) setActiveDescendant(undefined);
  }, [props.open]);

  return (
    <SearchDialog {...search} {...props}>
      <SearchDialogOverlay />
      <SearchDialogContent>
        <SearchDialogHeader>
          <SearchDialogIcon />
          <SearchDialogInput
            aria-activedescendant={activeDescendant}
            aria-autocomplete="list"
            aria-controls="documentation-search-results"
            aria-expanded={props.open}
            aria-label="Search documentation"
            role="combobox"
          />
          <SearchDialogClose />
        </SearchDialogHeader>
        <SearchDialogList
          id="documentation-search-results"
          aria-label="Documentation search results"
          role="listbox"
          Item={({ item, onClick }) => (
            <DocumentationSearchResult
              item={item}
              onClick={onClick}
              onActiveDescendantChange={setActiveDescendant}
            />
          )}
        />
      </SearchDialogContent>
    </SearchDialog>
  );
}

function DocumentationSearchResult({
  item,
  onClick,
  onActiveDescendantChange,
}: {
  item: SearchItemType;
  onClick: () => void;
  onActiveDescendantChange: (id: string) => void;
}) {
  const { getActive, subscribeActive } = useSearch();
  const id = `documentation-search-${encodeURIComponent(item.id).replaceAll("%", "-")}`;

  useEffect(() => {
    const syncActive = () => {
      if (getActive() === item.id) onActiveDescendantChange(id);
    };
    syncActive();
    return subscribeActive(syncActive);
  }, [getActive, subscribeActive, id, item.id, onActiveDescendantChange]);

  return <SearchDialogListItem id={id} item={item} onClick={onClick} role="option" />;
}
