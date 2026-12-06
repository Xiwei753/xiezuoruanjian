#!/usr/bin/env python3
"""End-to-end material CRUD on synthetic data via the actual MCP process."""
import argparse
from datetime import date
import json
from pathlib import Path
import sys
import tempfile

from stdio_read_smoke import Mcp, seed, source_bytes, FIXTURE

LIST = 'list_starmap_library_materials'
CREATE = 'create_starmap_library_material'
UPDATE = 'update_starmap_library_material'
DELETE = 'delete_starmap_library_material'
PLACE = 'insert_starmap_library_material_reference'

def call(mcp, tool_name, **args):
    return mcp.call(tool_name, args)

def rejects(mcp, name, **args):
    mcp.rejects(name, args)

def keys(asset):
    return {'assetId': asset['assetId'], 'expectedRevision': asset['revision']}

def rows(mcp, library, **extra):
    result = call(mcp, LIST, library=library, **extra)
    return result['items'] if isinstance(result, dict) else result

def ids(mcp, library, **extra):
    return {r['assetId'] for r in rows(mcp, library, **extra)}

def new_map(mcp, title):
    return call(mcp, 'create_starmap', title=title)['starmapId']

def graph_nodes(mcp, starmap_id):
    data = call(mcp, 'get_starmap_graph', starmapId=starmap_id)
    return data.get('graph', data)['nodes']

def run(binary, root, log):
    args = ['--project-id', 'proj1']
    with Mcp(binary, root, args, log) as mcp:
        tools = {t['name'] for t in mcp.ok(mcp.rpc('tools/list'))['tools']}
        assert {LIST, CREATE, UPDATE, DELETE, PLACE} <= tools
        assert not any(x in tools for x in ('write_chapter', 'edit_chapter_body'))
        a = new_map(mcp, '素材 CRUD：合成甲图')
        b = new_map(mcp, '素材 CRUD：合成乙图')
        today = date.today().isoformat()
        stats_args = {'projectId':'proj1', 'startDate':today,'endDate':today,
                      'actor':'ai','objectType':'starmap_node'}
        stats_before = call(mcp, 'get_contribution_stats', **stats_args)
        materials = ids(mcp, 'project')
        asset = call(mcp, CREATE, library='project', title='合成素材', body='甲乙丙丁')
        assert asset['assetId'] not in materials
        assert asset['assetId'] in ids(mcp, 'project')
        assert not graph_nodes(mcp,a) and not graph_nodes(mcp,b), 'creation must not add an instance'
        assert asset.get('body')=='甲乙丙丁', asset
        updated = call(mcp, UPDATE, **keys(asset), title='合成新素材', body='甲乙丙丁戊')
        assert updated['revision'] != asset['revision']
        assert updated['body']=='甲乙丙丁戊' and updated['title']=='合成新素材'
        rejects(mcp, UPDATE, **keys(asset), title='旧版本不能覆盖')
        stats_before_place = call(mcp, 'get_contribution_stats', **stats_args)
        one = call(mcp, PLACE, **keys(updated), starmapId=a, x=10, y=20)
        two = call(mcp, PLACE, **keys(updated), starmapId=b, x=30, y=40)
        stats_after_place = call(mcp, 'get_contribution_stats', **stats_args)
        initial = stats_before['total']
        edit = stats_before_place['total']
        placed = stats_after_place['total']
        assert edit['createdObjects'] == initial['createdObjects'] + 1, (initial,edit)
        assert edit['updatedObjects'] == initial['updatedObjects'] + 1, (initial,edit)
        assert edit['insertedChars'] > initial['insertedChars'], (initial,edit)
        assert placed['linkedObjects'] == edit['linkedObjects'] + 2, (edit,placed)
        for field in ('insertedChars','deletedChars','modifiedChars'):
            assert placed[field] == edit[field], (field,edit,placed)
        assert stats_after_place['retainedTotalChars'] == stats_before_place['retainedTotalChars']
        assert one['assetId']==updated['assetId']==two['assetId']
        assert one['nodeId'] != two['nodeId']
        rejects(mcp, DELETE, **keys(updated))
        revised = call(mcp, UPDATE, **keys(updated), title='两图共享新标题', summary='合成摘要')
        assert all(graph_nodes(mcp,s)[0]['title']=='两图共享新标题' for s in [a,b])
        for starmap_id, position in [(a,(10,20)),(b,(30,40))]:
            pos = graph_nodes(mcp,starmap_id)[0]['position']
            assert (pos['x'],pos['y'])==position
        with Mcp(binary, root, ['--project-id', 'proj1', '--root-starmap-id', a], log) as restricted:
            # Observation from the authorized canvas can never grant changes to b.
            rows(restricted,'project', starmapId=a)
            rejects(restricted, UPDATE, **keys(revised), title='未授权共享修改')
            rejects(restricted, DELETE, **keys(revised))
        for starmap in (a,b):
            node = graph_nodes(mcp,starmap)[0]
            call(mcp,'delete_starmap_node',starmapId=starmap,nodeId=node['id'],
                 expectedRevision=node['updatedAt'])
        after_instances = call(mcp, 'get_contribution_stats', **stats_args)
        assert after_instances['retainedTotalChars'] > stats_before['retainedTotalChars']
        with Mcp(binary, root, args, log) as reopened:
            assert revised['assetId'] in ids(reopened, 'project')
            target = {'kind':'nodeAsset', 'projectId':'proj1', 'objectId':revised['assetId']}
            tag = call(reopened, 'create_tag', projectId='proj1', name='合成素材标签')
            call(reopened, 'set_tag_bindings', projectId='proj1', target=target, tagIds=[tag['tagId']])
            rejects(reopened, DELETE, **keys(revised))
            assert revised['assetId'] in ids(reopened, 'project')
            call(reopened, 'set_tag_bindings', projectId='proj1', target=target, tagIds=[])
            result = call(reopened, DELETE, **keys(revised))
            assert result is True or result.get('deleted') is True, result
            assert revised['assetId'] not in ids(reopened,'project')
            rejects(reopened, UPDATE, **keys(revised), title='已删除')
            after_delete = call(reopened, 'get_contribution_stats', **stats_args)
            assert after_delete['retainedTotalChars'] == stats_before['retainedTotalChars']
            assert after_delete['total']['deletedChars'] > after_instances['total']['deletedChars']
        with Mcp(binary, root, ['--project-id', 'proj1', '--root-starmap-id', a], log) as global_owner:
            empty = ids(global_owner,'global')
            g = call(global_owner, CREATE, library='global', title='独立全局素材', body='全局节点说明')
            assert g['assetId'] not in empty and g['assetId'] in ids(global_owner,'global')
            with Mcp(binary, root, ['--project-id', 'proj1', '--root-starmap-id', b], log) as other:
                assert g['assetId'] not in ids(other,'global')
                rejects(other, UPDATE, **keys(g), title='不得通过裸 ID 修改')
                rejects(other, DELETE, **keys(g))
            g = call(global_owner, UPDATE, **keys(g), title='改后的全局素材', body='')
            assert g['title']=='改后的全局素材' and not g.get('body')
            result = call(global_owner, DELETE, **keys(g))
            assert result is True or result.get('deleted') is True, result
            assert g['assetId'] not in ids(global_owner,'global')
        print('project and global CRUD, stale revisions, retained shared positions, reference protection, restart and authorized scope passed')
        for label, stats in [('before material',stats_before),('before placements',stats_before_place),('after placements',stats_after_place)]:
            print('project AI contribution:',label,json.dumps(stats.get('total',stats),ensure_ascii=False,sort_keys=True))

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('binary')
    args = ap.parse_args()
    before = source_bytes(FIXTURE)
    with tempfile.TemporaryDirectory(prefix='sujian-mcp-material-') as tmp:
        root = Path(tmp)
        seed(root)
        with (root/'stderr').open('w+',encoding='utf-8') as log:
            try:
                run(str(Path(args.binary).resolve()), root, log)
            except Exception:
                log.seek(0)
                print(log.read(),file=sys.stderr)
                raise
        assert source_bytes(FIXTURE)==before
if __name__=='__main__':
    main()
