import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button, NumberField, Select, TextField } from "@/components/ui";
import { createDiscriminantDefinition, isDiscriminantDefinition, type DiscriminantDefinition } from "@/types/discriminant";
import { RoleDialog, type NumericDialogProps } from "./CorrelationDialog";
import { MultivariateRoles } from "./MultivariateRoles";
import { ValidationControls } from "./PartialLeastSquaresDialog";

export function DiscriminantDialog(props:NumericDialogProps<DiscriminantDefinition>){
  const {t}=useTranslation();
  const title=(key:string)=>t(`multivariate.discriminant.${key}`);
  const initial=props.initialValue?.definition.priors;
  const [pairs,setPairs]=useState<[string,number][]>(()=>initial?.type==="custom"?Object.entries(initial.probabilitiesByGroup):[["",0.5],["",0.5]]);
  return <RoleDialog {...props} categorical title={title("title")} invalid={title("invalid")} create={createDiscriminantDefinition}
    validate={d=>isDiscriminantDefinition(d) && (d.priors.type!=="custom" || pairs.length===Object.keys(d.priors.probabilitiesByGroup).length)}
    selected={d=>[...d.predictors,...(d.group.columnId?[d.group]:[])]}>
    {(d,set,disabled,fields)=>{
      const change=(next:[string,number][])=>{
        setPairs(next);
        set({...d,priors:{type:"custom",probabilitiesByGroup:Object.fromEntries(next)}});
      };
      return <>
        <Select label={title("group")} value={fields.some(f=>f.columnId===d.group.columnId && f.name===d.group.name && f.type===d.group.type) ? d.group.columnId : ""} disabled={disabled} onChange={e=>{
          const group=fields.find(f=>f.columnId===e.target.value);if(group)set({...d,group});
        }}>
          <option value="" disabled>{d.group.name ? t("tableTransform.missingColumn",{column:d.group.name}) : title("group")}</option>
          {fields.filter(f=>f.type!=="continuous").map(f=><option key={f.columnId} value={f.columnId}>{f.name}</option>)}
        </Select>
        <MultivariateRoles label={t("multivariate.pls.predictors")} fields={fields.filter(f=>f.type==="continuous")}
          selected={d.predictors} disabled={disabled} onChange={predictors=>set({...d,predictors})} />
        <Select label={t("multivariate.method")} value={d.method} disabled={disabled}
          onChange={e=>set({...d,method:e.target.value==="lda"?"lda":"qda"})}>
          <option value="lda">LDA</option><option value="qda">QDA</option>
        </Select>
        <Select label={title("priors")} value={d.priors.type} disabled={disabled} onChange={e=>{
          const type=e.target.value;
          if(type==="custom")change(pairs);
          else if(type==="equal" || type==="empirical")set({...d,priors:{type}});
        }}>{["equal","empirical","custom"].map(v=><option key={v} value={v}>{title(v)}</option>)}</Select>
        {d.priors.type==="custom" && <>
          {pairs.map(([name,value],i)=><div key={i}>
            <TextField aria-label={`${title("group")} ${i+1}`} disabled={disabled} value={name}
              onChange={e=>change(pairs.map((pair,j)=>i===j?[e.target.value,value]:pair))}/>
            <NumberField label={`${title("priors")} ${i+1}`} value={value || ""} min={0} max={1} step="any" disabled={disabled}
              onValueChange={v=>change(pairs.map((pair,j)=>i===j?[name,v??0]:pair))}/>
            <Button type="button" disabled={disabled || pairs.length<=2} onClick={()=>change(pairs.filter((_,j)=>j!==i))}>−</Button>
          </div>)}
          <Button type="button" disabled={disabled || pairs.length>=64} onClick={()=>change([...pairs,["",0]])}>+ {title("group")}</Button>
        </>}
        <ValidationControls value={d.validation} disabled={disabled} onChange={validation=>set({...d,validation})}/>
      </>;
    }}
  </RoleDialog>;
}
