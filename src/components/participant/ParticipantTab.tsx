import { useState, useMemo, useEffect } from "react";
import { DndContext, DragOverlay, PointerSensor, useSensor, useSensors, DragEndEvent, DragStartEvent, closestCenter } from "@dnd-kit/core";
import { SortableContext, horizontalListSortingStrategy, arrayMove } from "@dnd-kit/sortable";
import { EventTabType } from "../../types/event";
import { ParticipantItem, GroupItem } from "../../types/participant";
import { useEventStore } from "../../store/useEventStore";
import { ROLE_ORDER } from "./participantConstants";
import { ParticipantHeader } from "./ParticipantHeader";
import { ParticipantGroupCard } from "./ParticipantGroupCard";
import { ParticipantRow } from "./ParticipantRow";
import { AddGroupModal } from "./AddGroupModal";
import { AddParticipantModal } from "./AddParticipantModal";

interface ParticipantTabProps {
  eventId: string;
  tabId: string;
}

export const ParticipantTab = ({ eventId, tabId }: ParticipantTabProps) => {
  const {
    eventTabs,
    groups,
    participants,
    fetchGroups,
    fetchParticipants,
    createGroup,
    updateGroup,
    reorderGroups,
    updateParticipant,
    createParticipant,
    deleteParticipant,
  } = useEventStore();

  const [searchQuery, setSearchQuery] = useState("");
  const [isGroupModalOpen, setIsGroupModalOpen] = useState(false);
  const [isParticipantModalOpen, setIsParticipantModalOpen] = useState(false);
  const [activeParticipant, setActiveParticipant] = useState<ParticipantItem | null>(null);
  const [activeGroup, setActiveGroup] = useState<GroupItem | null>(null);

  // Check participant tab setting
  const currentTab = eventTabs[eventId]?.find((t) => t.id === tabId);
  const groupsEnabled =
    currentTab?.tabType === EventTabType.Participant
      ? (currentTab.settings?.groupsEnabled ?? true)
      : true;

  const sensors = useSensors(
    useSensor(PointerSensor, {
      activationConstraint: {
        distance: 5,
      },
    })
  );

  useEffect(() => {
    if (eventId && tabId) {
      fetchGroups(tabId);
      fetchParticipants(tabId);
    }
  }, [eventId, tabId, fetchGroups, fetchParticipants]);

  // Filter participants by search query
  const filteredParticipants = useMemo(() => {
    return participants.filter((p) =>
      p.name.toLowerCase().includes(searchQuery.toLowerCase())
    );
  }, [participants, searchQuery]);

  // Categorize for grouped view
  const groupedData = useMemo(() => {
    const map = new Map<string | null, ParticipantItem[]>();

    groups.forEach((g) => map.set(g.id, []));
    map.set(null, []); // Unassigned group

    filteredParticipants.forEach((p) => {
      const groupKey = p.groupId && groups.some((g) => g.id === p.groupId) ? p.groupId : null;
      map.set(groupKey, [...(map.get(groupKey) || []), p]);
    });

    return map;
  }, [groups, filteredParticipants]);

  // Sorted participants for the single combined card view
  const { teachers, nonTeachers } = useMemo(() => {
    return {
      teachers: filteredParticipants.filter((m) => m.role === "teacher"),
      nonTeachers: filteredParticipants
        .filter((m) => m.role !== "teacher")
        .sort((a, b) => ROLE_ORDER[a.role] - ROLE_ORDER[b.role]),
    };
  }, [filteredParticipants]);

  const handleDragStart = (event: DragStartEvent) => {
    const { active } = event;
    const isGroup = active.data?.current?.type === "group";

    if (isGroup) {
      const g = groups.find((grp) => grp.id === active.id);
      if (g) setActiveGroup(g);
      return;
    }

    const item = participants.find((p) => p.id === active.id);
    if (item) setActiveParticipant(item);
  };

  const handleDragEnd = async (event: DragEndEvent) => {
    const { active, over } = event;
    setActiveParticipant(null);
    setActiveGroup(null);

    if (!over) return;

    // Reorder group
    if (active.data?.current?.type === "group") {
      if (active.id !== over.id) {
        const oldIndex = groups.findIndex((g) => g.id === active.id);
        const newIndex = groups.findIndex((g) => g.id === over.id);

        if (oldIndex !== -1 && newIndex !== -1) {
          const reordered = arrayMove(groups, oldIndex, newIndex);
          await reorderGroups(reordered.map((g) => g.id));
        }
      }
      return;
    }

    // Drag participant
    const participantId = active.id as string;
    const targetGroupId = over.id === "unassigned" ? null : (over.id as string);

    const currentParticipant = participants.find((p) => p.id === participantId);
    if (!currentParticipant || currentParticipant.groupId === targetGroupId) return;

    await updateParticipant({
      ...currentParticipant,
      groupId: targetGroupId,
    });
  };

  const unassigned = groupedData.get(null) || [];

  return (
    <div className="flex flex-col h-full space-y-6">
      <ParticipantHeader
        searchQuery={searchQuery}
        onSearchChange={setSearchQuery}
        onOpenGroupModal={() => setIsGroupModalOpen(true)}
        onOpenParticipantModal={() => setIsParticipantModalOpen(true)}
        showAddGroup={groupsEnabled}
      />

      {!groupsEnabled ? (
        /* Combined Card (When groups are disabled) */
        filteredParticipants.length === 0 ? (
          <div className="flex flex-col items-center justify-center py-16 px-4 text-center border-2 border-dashed border-slate-800/70 rounded-2xl bg-slate-900/30">
            <h3 className="text-sm font-semibold text-slate-200">No participants yet</h3>
            <p className="text-xs text-slate-400 mt-1">Add participants to build your roster.</p>
          </div>
        ) : (
          <div className="w-full bg-slate-900/60 border border-slate-800/80 rounded-2xl overflow-hidden backdrop-blur-md shadow-lg flex flex-col max-h-[calc(100vh-220px)]">
            <div className="flex items-center justify-between px-4 py-3 bg-slate-900/90 border-b border-slate-800/70 select-none">
              <span className="text-sm font-semibold text-slate-100">All Participants</span>
              <span className="text-[11px] bg-slate-800 border border-slate-700/50 text-slate-300 px-2 py-0.5 rounded-full font-medium">
                {filteredParticipants.length}
              </span>
            </div>

            <div className="p-3.5 flex-1 flex flex-col gap-2.5 overflow-y-auto">
              {teachers.map((person) => (
                <ParticipantRow key={person.id} person={person} onDelete={deleteParticipant} />
              ))}
              {teachers.length > 0 && nonTeachers.length > 0 && (
                <div className="border-t border-slate-800/80 my-1" />
              )}
              {nonTeachers.map((person) => (
                <ParticipantRow key={person.id} person={person} onDelete={deleteParticipant} />
              ))}
            </div>
          </div>
        )
      ) : (
        /* Multi-Group Card (When groups are enabled) */
        <DndContext
          sensors={sensors}
          collisionDetection={closestCenter}
          autoScroll={{ threshold: { x: 0.15, y: 0.15 }, acceleration: 15 }}
          onDragStart={handleDragStart}
          onDragEnd={handleDragEnd}
        >
          {groups.length === 0 && participants.length === 0 ? (
            <div className="flex flex-col items-center justify-center py-16 px-4 text-center border-2 border-dashed border-slate-800/70 rounded-2xl bg-slate-900/30">
              <h3 className="text-sm font-semibold text-slate-200">No participants or groups yet</h3>
              <p className="text-xs text-slate-400 mt-1">Create groups and add members to organise your roster.</p>
            </div>
          ) : (
            <div className="flex flex-row gap-5 overflow-x-auto pb-4 items-start scrollbar-thin scrollbar-thumb-slate-800">
              <SortableContext items={groups.map((g) => g.id)} strategy={horizontalListSortingStrategy}>
                {groups.map((group) => (
                  <ParticipantGroupCard
                    key={group.id}
                    id={group.id}
                    title={group.name}
                    members={groupedData.get(group.id) || []}
                    onDeleteParticipant={deleteParticipant}
                    onRename={(newName) => updateGroup(group.id, newName)}
                  />
                ))}
              </SortableContext>

              <ParticipantGroupCard
                id="unassigned"
                title="Unassigned"
                members={unassigned}
                isUnassigned
                onDeleteParticipant={deleteParticipant}
              />
            </div>
          )}

          <DragOverlay>
            {activeParticipant && (
              <div className="opacity-90 shadow-2xl scale-[1.02] pointer-events-none w-72">
                <ParticipantRow person={activeParticipant} />
              </div>
            )}
            {activeGroup && (
              <div className="opacity-80 shadow-2xl rotate-1 scale-[1.02] pointer-events-none w-80">
                <ParticipantGroupCard
                  id={activeGroup.id}
                  title={activeGroup.name}
                  members={groupedData.get(activeGroup.id) || []}
                  onDeleteParticipant={() => {}}
                />
              </div>
            )}
          </DragOverlay>
        </DndContext>
      )}

      <AddGroupModal
        isOpen={isGroupModalOpen}
        onClose={() => setIsGroupModalOpen(false)}
        onSubmit={async (name) => {
          await createGroup({ id: crypto.randomUUID(), eventId: tabId, name });
        }}
      />

      <AddParticipantModal
        isOpen={isParticipantModalOpen}
        groups={groupsEnabled ? groups : []}
        onClose={() => setIsParticipantModalOpen(false)}
        onSubmit={async (data) => {
          await createParticipant({
            id: crypto.randomUUID(),
            eventId: tabId,
            ...data,
            groupId: groupsEnabled ? data.groupId : null,
          });
        }}
      />
    </div>
  );
};
